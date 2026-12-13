use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};

use crate::diff::{Docs, KINDS};
use crate::files::Files;
use crate::maps::Def;

const ROMFS: &str = "romfs";
const END: &str = ".bcett.byml.zs";

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    pub name: String,
    pub root: PB,
}

fn romfs_of(f: &P) -> Option<PB> {
    let own: PB = f.join(ROMFS);
    if own.is_dir() {
        return Some(own);
    }
    let named: bool = f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(ROMFS));
    (named && f.is_dir()).then(|| f.to_path_buf())
}

fn staged(f: &P) -> Vec<PB> {
    let Ok(d) = fs::read_dir(f.join("stage")) else {
        return Vec::new();
    };
    d.flatten().map(|e| e.path().join(ROMFS)).filter(|p| p.is_dir()).collect()
}

pub fn find(f: &P) -> Res<Mod> {
    let root: PB = match romfs_of(f) {
        Some(r) => r,
        None => match &staged(f)[..] {
            [one] => one.clone(),
            _ => return Err(Error::Msg(format!("{} is not a built mod: choose the folder that holds romfs", f.display()))),
        },
    };
    let text = |p: &P| p.file_name().and_then(|n| n.to_str()).unwrap_or("mod").to_string();
    let name: String = root.parent().map(text).unwrap_or_else(|| text(&root));
    Ok(Mod { name, root })
}

pub fn all(folders: &[PB]) -> Res<Vec<Mod>> {
    let found: Vec<Mod> = folders.iter().map(|f| find(f)).collect::<Res<Vec<Mod>>>()?;
    let twice = |n: &str| found.iter().filter(|m| m.name == n).count() > 1;
    Ok(found.iter().enumerate().map(|(i, m)| Mod { name: if twice(&m.name) { format!("{} ({})", m.name, i + 1) } else { m.name.clone() }, root: m.root.clone() }).collect())
}

fn join(root: &P, rel: &str) -> PB {
    rel.split('/').fold(root.to_path_buf(), |a, s| a.join(s))
}

impl Mod {
    pub fn has(&self, d: &Def) -> bool {
        KINDS.iter().any(|k| join(&self.root, &d.banc_rel(k)).is_file())
    }

    pub fn read(&self, rel: &str) -> Res<Option<Vec<u8>>> {
        let p: PB = join(&self.root, rel);
        Ok(if p.is_file() { Some(fs::read(&p)?) } else { None })
    }

    pub fn docs(&self, d: &Def, game: &mut Files) -> Res<Docs> {
        let mut out: Docs = [None, None];
        for (o, k) in out.iter_mut().zip(KINDS) {
            let rel: String = d.banc_rel(k);
            let Some(b) = self.read(&rel)? else {
                continue;
            };
            let n: Node = Byml::view(&game.unpack(&b)?)?;
            if n.get("Actors").and_then(Node::as_arr).is_none() {
                return Err(Error::Msg(format!("{rel} of the mod has no list of actors")));
            }
            *o = Some(n);
        }
        Ok(out)
    }

    pub fn lost(&self, defs: &[Def]) -> Option<String> {
        let known: BS<String> = defs.iter().flat_map(|d| KINDS.map(|k| d.banc_rel(k).to_lowercase())).collect();
        let top: PB = self.root.join("Banc");
        let mut bad: Vec<String> = Vec::new();
        for area in fs::read_dir(&top).into_iter().flatten().flatten() {
            let folder: String = area.file_name().to_string_lossy().into_owned();
            for f in fs::read_dir(area.path()).into_iter().flatten().flatten() {
                let rel: String = format!("Banc/{folder}/{}", f.file_name().to_string_lossy());
                if rel.ends_with(END) && !known.contains(&rel.to_lowercase()) {
                    bad.push(rel);
                }
            }
        }
        bad.sort();
        let first: Vec<&str> = bad.iter().take(5).map(String::as_str).collect();
        (!bad.is_empty()).then(|| format!("{} has {} placement files that are of no map in this list, so what they change is not shown: {}", self.name, bad.len(), first.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn dir(n: &str) -> PB {
        let d: PB = env::temp_dir().join(format!("ootrr-devtools-mods-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_mod_is_its_folder_its_romfs_or_the_one_stage_under_it() {
        let d: PB = dir("find");
        fs::create_dir_all(d.join("A/romfs/Banc")).unwrap();
        fs::create_dir_all(d.join("B/stage/C/romfs")).unwrap();
        assert_eq!(find(&d.join("A")).unwrap(), Mod { name: "A".into(), root: d.join("A/romfs") });
        assert_eq!(find(&d.join("A/romfs")).unwrap().name, "A");
        assert_eq!(find(&d.join("B")).unwrap().name, "C");
        assert!(find(&d).is_err());
        let two: Vec<Mod> = all(&[d.join("A"), d.join("A/romfs")]).unwrap();
        assert_eq!([two[0].name.as_str(), two[1].name.as_str()], ["A (1)", "A (2)"]);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_placement_file_of_no_map_is_told() {
        let d: PB = dir("lost");
        fs::create_dir_all(d.join("romfs/Banc/X")).unwrap();
        fs::write(d.join("romfs/Banc/X/Y_Static.bcett.byml.zs"), b"").unwrap();
        let m: Mod = find(&d).unwrap();
        assert!(m.lost(&[]).unwrap().ends_with("Banc/X/Y_Static.bcett.byml.zs"));
        let y: Def = Def { base: "Y".into(), area: "X".into(), body: "Y".into(), tiles: BS::new(), variant: false };
        assert_eq!(m.lost(&[y]), None);
        fs::remove_dir_all(&d).unwrap();
    }
}
