use std::fs;
use std::path::{Component, Path as P, PathBuf as PB};

use crate::error::{Error, Res};
use crate::long_paths;

pub struct Pack {
    pub root: PB,
    pub work: PB,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Eden,
    Hookshot,
    Longshot,
    Nx2navi,
}

impl Host {
    pub fn parse(s: &str) -> Option<Host> {
        match s {
            "eden" | "lichii" => Some(Host::Eden),
            "hookshot" => Some(Host::Hookshot),
            "longshot" => Some(Host::Longshot),
            "nx2navi" => Some(Host::Nx2navi),
            _ => None,
        }
    }

    pub fn flat(self) -> bool {
        matches!(self, Host::Hookshot | Host::Longshot | Host::Nx2navi)
    }

    pub fn no_title(self) -> bool {
        matches!(self, Host::Hookshot | Host::Longshot | Host::Nx2navi)
    }

    pub fn one_table(self) -> bool {
        matches!(self, Host::Hookshot | Host::Longshot)
    }

    pub fn id(self) -> &'static str {
        match self {
            Host::Eden => "eden",
            Host::Hookshot => "hookshot",
            Host::Longshot => "longshot",
            Host::Nx2navi => "nx2navi",
        }
    }
}

fn root_of(load: &P, title: &str, name: &str, host: Host) -> PB {
    if host.no_title() {
        load.join(name)
    } else {
        load.join(title.to_ascii_uppercase()).join(name)
    }
}

pub const WORK: &str = ".new";
pub const OLD: &str = ".old";
const HALF: &str = ".old.part";
const PARTS: [&str; 2] = ["romfs", "exefs"];

fn back(root: &P, from: &P) -> Res<()> {
    if !from.is_dir() {
        return Ok(());
    }
    for d in PARTS {
        let kept: PB = from.join(d);
        let live: PB = root.join(d);
        if kept.is_dir() && !live.exists() {
            fs::rename(&kept, &live)?;
        }
    }
    fs::remove_dir_all(from)?;
    Ok(())
}

pub fn undo(root: &P) -> Res<()> {
    back(root, &root.join(HALF))?;
    let old: PB = root.join(OLD);
    if !old.is_dir() {
        return Ok(());
    }
    for d in PARTS {
        let live: PB = root.join(d);
        if live.is_dir() {
            fs::remove_dir_all(&live)?;
        }
    }
    back(root, &old)
}

pub fn settle(root: &P) -> Res<()> {
    let old: PB = root.join(OLD);
    if old.is_dir() {
        fs::remove_dir_all(&old)?;
    }
    Ok(())
}

pub fn finish<T>(root: &P, r: Res<T>) -> Res<T> {
    match r {
        Ok(v) => {
            settle(root)?;
            Ok(v)
        }
        Err(e) => match undo(root) {
            Ok(()) => Err(e),
            Err(u) => Err(Error::Msg(format!("{e}. The mod folder {} could not be put back as it was: {u}", root.display()))),
        },
    }
}

fn is_title(s: &str) -> bool {
    s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_name(s: &str) -> bool {
    let ok_chars: bool = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '!' | '.'));
    !s.is_empty() && s.len() <= 64 && ok_chars && !s.contains("..") && s.trim() == s
}

pub fn rel(r: &str) -> Res<PB> {
    let mut out: PB = PB::new();
    for c in P::new(r).components() {
        match c {
            Component::Normal(n) if !n.to_string_lossy().contains(':') => out.push(n),
            _ => return Err(Error::BadPath(r.to_string())),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(Error::BadPath(r.to_string()));
    }
    Ok(out)
}

impl Pack {
    pub fn create(load: &P, title: &str, name: &str) -> Res<Pack> {
        Self::create_for(load, title, name, Host::Eden)
    }

    pub fn create_for(load: &P, title: &str, name: &str, host: Host) -> Res<Pack> {
        if !is_title(title) {
            return Err(Error::BadPath(title.to_string()));
        }
        if !is_name(name) {
            return Err(Error::BadPath(name.to_string()));
        }
        let root: PB = root_of(load, title, name, host);
        fs::create_dir_all(root.join("romfs"))?;
        fs::create_dir_all(root.join("exefs"))?;
        Ok(Pack { work: root.clone(), root })
    }

    pub fn begin(load: &P, title: &str, name: &str) -> Res<Pack> {
        Self::begin_for(load, title, name, Host::Eden)
    }

    pub fn begin_for(load: &P, title: &str, name: &str, host: Host) -> Res<Pack> {
        if !is_title(title) {
            return Err(Error::BadPath(title.to_string()));
        }
        if !is_name(name) {
            return Err(Error::BadPath(name.to_string()));
        }
        let root: PB = root_of(load, title, name, host);
        let work: PB = root.join(WORK);
        if work.is_dir() {
            fs::remove_dir_all(&work)?;
        }
        fs::create_dir_all(work.join("romfs"))?;
        fs::create_dir_all(work.join("exefs"))?;
        Ok(Pack { root, work })
    }

    pub fn root_for(load: &P, title: &str, name: &str, host: Host) -> Res<PB> {
        if !is_title(title) {
            return Err(Error::BadPath(title.to_string()));
        }
        if !is_name(name) {
            return Err(Error::BadPath(name.to_string()));
        }
        Ok(root_of(load, title, name, host))
    }

    pub fn commit(&self) -> Res<()> {
        self.swap()?;
        settle(&self.root)
    }

    pub fn swap(&self) -> Res<()> {
        if self.work == self.root {
            return Ok(());
        }
        if let Some(l) = long_paths::find(&self.work, &self.root) {
            fs::remove_dir_all(&self.work)?;
            return Err(Error::Msg(long_paths::message(&l)));
        }
        undo(&self.root)?;
        let r: Res<()> = self.trade();
        if r.is_err() {
            return finish(&self.root, r);
        }
        Ok(())
    }

    fn trade(&self) -> Res<()> {
        let half: PB = self.root.join(HALF);
        fs::create_dir_all(&half)?;
        for d in PARTS {
            let live: PB = self.root.join(d);
            if live.is_dir() {
                fs::rename(&live, half.join(d))?;
            }
        }
        fs::rename(&half, self.root.join(OLD))?;
        for d in PARTS {
            fs::rename(self.work.join(d), self.root.join(d))?;
        }
        fs::remove_dir_all(&self.work)?;
        Ok(())
    }

    pub fn clean(load: &P, title: &str, name: &str) -> Res<()> {
        if !is_title(title) {
            return Err(Error::BadPath(title.to_string()));
        }
        if !is_name(name) {
            return Err(Error::BadPath(name.to_string()));
        }
        let root: PB = load.join(title.to_ascii_uppercase()).join(name);
        for d in ["romfs", "exefs"] {
            let p: PB = root.join(d);
            if p.is_dir() {
                fs::remove_dir_all(&p)?;
            }
        }
        Ok(())
    }

    pub fn write_exefs(&self, r: &str, data: &[u8]) -> Res<PB> {
        self.put("exefs", r, data)
    }

    pub fn write_romfs(&self, r: &str, data: &[u8]) -> Res<PB> {
        self.put("romfs", r, data)
    }

    fn put(&self, top: &str, r: &str, data: &[u8]) -> Res<PB> {
        let p: PB = self.work.join(top).join(rel(r)?);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&p, data)?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staged_build_replaces_the_old_mod_only_on_commit() {
        let d: PB = std::env::temp_dir().join(format!("ootrr_pack_stage_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let old: Pack = Pack::create(&d, "0400486024DEC000", "Test Mod").unwrap();
        old.write_romfs("Old/File.bin", b"old").unwrap();
        let new: Pack = Pack::begin(&d, "0400486024DEC000", "Test Mod").unwrap();
        new.write_romfs("New/File.bin", b"new").unwrap();
        assert!(old.root.join("romfs").join("Old").join("File.bin").is_file());
        assert!(!old.root.join("romfs").join("New").exists());
        new.commit().unwrap();
        assert!(!old.root.join("romfs").join("Old").exists());
        assert_eq!(fs::read(old.root.join("romfs").join("New").join("File.bin")).unwrap(), b"new");
        assert!(old.root.join("exefs").is_dir());
        assert!(!old.root.join(WORK).exists());
        let again: Pack = Pack::begin(&d, "0400486024DEC000", "Test Mod").unwrap();
        drop(again);
        assert_eq!(fs::read(old.root.join("romfs").join("New").join("File.bin")).unwrap(), b"new");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_build_with_a_too_long_path_leaves_the_old_mod() {
        let d: PB = std::path::absolute(tmp("long_commit")).unwrap();
        let old: Pack = Pack::create(&d, "0400486024DEC000", "Long").unwrap();
        old.write_romfs("Old/File.bin", b"old").unwrap();
        let base: usize = old.root.join("romfs").join("x").as_os_str().to_string_lossy().encode_utf16().count();
        let ok: Pack = Pack::begin(&d, "0400486024DEC000", "Long").unwrap();
        ok.write_romfs(&"a".repeat(long_paths::LIMIT - 1 - base + 1), b"ok").unwrap();
        ok.commit().unwrap();
        let bad: Pack = Pack::begin(&d, "0400486024DEC000", "Long").unwrap();
        bad.write_romfs(&"b".repeat(long_paths::LIMIT - base + 1), b"new").unwrap();
        let e: String = bad.commit().unwrap_err().to_string();
        assert!(e.starts_with("The mod was not written: 1 of its files"), "{e}");
        assert!(e.contains(&format!("Longest ({} characters)", long_paths::LIMIT)), "{e}");
        assert!(!old.root.join(WORK).exists());
        assert!(old.root.join("romfs").join("a".repeat(long_paths::LIMIT - base)).is_file());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_commit_that_cannot_move_the_new_files_in_keeps_the_old_mod() {
        let d: PB = tmp("commit_keep");
        let old: Pack = Pack::create(&d, "0400486024DEC000", "Keep").unwrap();
        old.write_romfs("Old/File.bin", b"old").unwrap();
        old.write_exefs("main.bin", b"old").unwrap();
        let new: Pack = Pack::begin(&d, "0400486024DEC000", "Keep").unwrap();
        new.write_romfs("New/File.bin", b"new").unwrap();
        fs::remove_dir_all(new.work.join("exefs")).unwrap();
        assert!(new.commit().is_err());
        let kept: Option<Vec<u8>> = fs::read(old.root.join("romfs").join("Old").join("File.bin")).ok();
        let fresh: bool = old.root.join("romfs").join("New").exists();
        let exe: Option<Vec<u8>> = fs::read(old.root.join("exefs").join("main.bin")).ok();
        let _ = fs::remove_dir_all(&d);
        assert_eq!(kept.as_deref(), Some(&b"old"[..]), "the old romfs is gone");
        assert!(!fresh, "the new romfs was moved in by a commit that failed");
        assert_eq!(exe.as_deref(), Some(&b"old"[..]), "the old exefs is gone");
    }

    fn top(p: &P) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        out.sort();
        out
    }

    #[test]
    fn a_swapped_build_that_fails_later_gives_the_old_mod_back() {
        let d: PB = tmp("swap_undo");
        let old: Pack = Pack::create(&d, "0400486024DEC000", "Held").unwrap();
        old.write_romfs("Old/File.bin", b"old").unwrap();
        fs::remove_dir(old.root.join("exefs")).unwrap();
        let new: Pack = Pack::begin(&d, "0400486024DEC000", "Held").unwrap();
        new.write_romfs("New/File.bin", b"new").unwrap();
        new.swap().unwrap();
        assert_eq!(top(&new.root), vec![OLD, "exefs", "romfs"]);
        assert!(new.root.join("romfs").join("New").join("File.bin").is_file());
        let e: String = finish::<()>(&new.root, Err(Error::Msg("late".to_string()))).unwrap_err().to_string();
        assert_eq!(e, "late");
        assert_eq!(top(&new.root), vec!["romfs"]);
        assert_eq!(top(&new.root.join("romfs")), vec!["Old"]);
        assert_eq!(fs::read(new.root.join("romfs").join("Old").join("File.bin")).unwrap(), b"old");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_swapped_first_build_that_fails_later_leaves_no_mod_and_one_that_ends_well_leaves_only_the_mod() {
        let d: PB = tmp("swap_first");
        let bad: Pack = Pack::begin(&d, "0400486024DEC000", "First").unwrap();
        bad.write_romfs("New/File.bin", b"new").unwrap();
        bad.swap().unwrap();
        assert!(finish::<()>(&bad.root, Err(Error::Msg("late".to_string()))).is_err());
        assert!(top(&bad.root).is_empty(), "{:?}", top(&bad.root));
        let good: Pack = Pack::begin(&d, "0400486024DEC000", "First").unwrap();
        good.write_romfs("New/File.bin", b"new").unwrap();
        good.swap().unwrap();
        assert_eq!(finish(&good.root, Ok(7)).unwrap(), 7);
        assert_eq!(top(&good.root), vec!["exefs", "romfs"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_build_over_one_that_was_never_finished_starts_from_the_mod_before_it() {
        let d: PB = tmp("swap_stale");
        let old: Pack = Pack::create(&d, "0400486024DEC000", "Stale").unwrap();
        old.write_romfs("Old/File.bin", b"old").unwrap();
        let cut: Pack = Pack::begin(&d, "0400486024DEC000", "Stale").unwrap();
        cut.write_romfs("Half/File.bin", b"half").unwrap();
        cut.swap().unwrap();
        let next: Pack = Pack::begin(&d, "0400486024DEC000", "Stale").unwrap();
        next.write_romfs("New/File.bin", b"new").unwrap();
        next.swap().unwrap();
        assert_eq!(top(&next.root.join(OLD).join("romfs")), vec!["Old"]);
        assert!(finish::<()>(&next.root, Err(Error::Msg("late".to_string()))).is_err());
        assert_eq!(top(&next.root), vec!["exefs", "romfs"]);
        assert_eq!(top(&next.root.join("romfs")), vec!["Old"]);
        let _ = fs::remove_dir_all(&d);
    }

    fn tmp(tag: &str) -> PB {
        let pb: PB = std::env::temp_dir().join(format!("ootrr_{}_{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&pb);
        pb
    }

    #[test]
    fn clean_empties_the_two_mod_folders_and_nothing_else() {
        let load: PB = tmp("clean");
        let pk: Pack = Pack::create(&load, "0400486024dec000", "Test Mod").unwrap();
        pk.write_romfs("A/b.bin", b"x").unwrap();
        fs::write(pk.root.join("notes.txt"), b"keep").unwrap();
        Pack::clean(&load, "0400486024dec000", "Test Mod").unwrap();
        assert!(!pk.root.join("romfs").exists());
        assert!(pk.root.join("notes.txt").is_file());
        assert!(Pack::clean(&load, "0400486024dec000", "..").is_err());
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn creates_layout() {
        let load: PB = tmp("layout");
        let pk: Pack = Pack::create(&load, "0400486024dec000", "Test Mod").unwrap();
        assert!(pk.root.join("romfs").is_dir());
        assert!(pk.root.join("exefs").is_dir());
        assert!(pk.root.ends_with(P::new("0400486024DEC000").join("Test Mod")));
        let flat: Pack = Pack::create_for(&load, "0400486024dec000", "randomizer-seed", Host::Hookshot).unwrap();
        assert!(flat.root.join("romfs").is_dir());
        assert!(flat.root.ends_with("randomizer-seed"));
        assert!(!flat.root.to_string_lossy().contains("0400486024DEC000"));
        let same: Pack = Pack::create_for(&load, "0400486024dec000", "Navi Mod", Host::Nx2navi).unwrap();
        assert!(same.root.ends_with("Navi Mod"));
        let long: Pack = Pack::create_for(&load, "0400486024dec000", "zz-ootrr-seed", Host::Longshot).unwrap();
        assert!(long.root.join("romfs").is_dir());
        assert_eq!(long.root, load.join("zz-ootrr-seed"));
        for h in [Host::Eden, Host::Hookshot, Host::Longshot, Host::Nx2navi] {
            assert_eq!(Host::parse(h.id()), Some(h));
        }
        assert!(Host::Longshot.one_table() && Host::Hookshot.one_table());
        assert!(!Host::Nx2navi.one_table() && !Host::Eden.one_table());
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn writes_nested_files() {
        let load: PB = tmp("nested");
        let pk: Pack = Pack::create(&load, "0400486024DEC000", "Nested").unwrap();
        let p: PB = pk.write_romfs("a/b/c.bin", &[1, 2, 3]).unwrap();
        assert_eq!(fs::read(&p).unwrap(), vec![1, 2, 3]);
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn rejects_bad_names_and_paths() {
        let load: PB = tmp("bad");
        assert!(Pack::create(&load, "xyz", "ok").is_err());
        assert!(Pack::create(&load, "0400486024DEC000", "..").is_err());
        assert!(Pack::create(&load, "0400486024DEC000", "a/b").is_err());
        assert!(Pack::create(&load, "0400486024DEC000", "a:b").is_err());
        let pk: Pack = Pack::create(&load, "0400486024DEC000", "Safe").unwrap();
        assert!(pk.write_exefs("../escape.bin", &[0]).is_err());
        assert!(pk.write_exefs("/abs.bin", &[0]).is_err());
        assert!(pk.write_exefs("C:\\abs.bin", &[0]).is_err());
        assert!(pk.write_exefs("f:stream", &[0]).is_err());
        assert!(pk.write_exefs("", &[0]).is_err());
        let _ = fs::remove_dir_all(&load);
    }
}
