use std::collections::HashMap as Map;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};
use ootrr_core::sarc::{self, Entry};

use crate::actors::Actors;
use crate::body::{Ground, Places};
use crate::files::Files;

const PACK: &str = "Pack/Bootup.Nin_Ounce_NVN2.pack.zs";
const CONFIG: &str = "Phive/Config/PhiveConfig.byml";
const NONE: &str = "Undefined";
pub const MOST: usize = u16::MAX as usize;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mats {
    pub mat: Vec<String>,
    pub sub: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Labels {
    pub rows: Vec<[Option<String>; 2]>,
    pub of: Vec<u16>,
    pub note: Option<String>,
}

fn names(doc: &Node, key: &str) -> Res<Vec<String>> {
    let list: &[Node] = doc.get(key).and_then(Node::as_arr).ok_or_else(|| Error::Msg(format!("{CONFIG} has no list {key}")))?;
    list.iter()
        .map(|n| n.as_str().or_else(|| n.get("ComponentName").and_then(Node::as_str)).map(str::to_string).ok_or_else(|| Error::Msg(format!("{CONFIG}: a row of {key} has no name"))))
        .collect()
}

pub fn from_config(doc: &Node) -> Res<Mats> {
    Ok(Mats { mat: names(doc, "MaterialCollection")?, sub: names(doc, "SubMaterialCollection")? })
}

pub fn read(fs: &mut Files) -> Res<Mats> {
    let b: Vec<u8> = fs.read_zs(PACK)?;
    let pack: Vec<Entry> = sarc::parse(&b)?;
    let e: &Entry = sarc::get(&pack, CONFIG).ok_or_else(|| Error::Msg(format!("{PACK} has no {CONFIG}")))?;
    from_config(&Byml::view(&e.data)?)
}

pub fn cached<'a>(actors: &'a mut Actors, fs: &mut Files) -> Result<&'a Mats, &'a str> {
    let got: &Result<Mats, String> = actors.mats.get_or_insert_with(|| read(fs).map_err(|e| e.to_string()));
    got.as_ref().map_err(String::as_str)
}

impl Mats {
    pub fn name(&self, m: [u32; 2]) -> Option<String> {
        let a: &str = self.mat.get(m[0] as usize)?;
        let b: &str = self.sub.get(m[1] as usize)?;
        Some(if b == NONE { a.to_string() } else { format!("{a}:{b}") })
    }
}

fn owner(g: &Ground, i: usize, places: &Places) -> Option<String> {
    let k: usize = g.of.partition_point(|o| o.0 <= i);
    let h: u64 = g.of.get(k.checked_sub(1)?)?.1;
    places.get(&h).map(|p| p.actor.clone()).filter(|a| h != 0 && !a.is_empty())
}

pub fn label(g: &Ground, mats: Result<&Mats, &str>, places: &Places) -> Res<Labels> {
    let mut out: Labels = Labels { note: mats.err().map(|e| format!("the game's material names can't be read: {e}")), ..Labels::default() };
    let mut seen: Map<[Option<String>; 2], u16> = Map::new();
    for i in 0..g.tris.len() {
        let m: Option<String> = mats.ok().zip(g.mats.get(i).copied().flatten()).and_then(|(n, m)| n.name(m));
        let key: [Option<String>; 2] = [m, owner(g, i, places)];
        let next: usize = seen.len();
        let id: u16 = match seen.get(&key) {
            Some(v) => *v,
            None if next < MOST => {
                seen.insert(key.clone(), next as u16);
                out.rows.push(key);
                next as u16
            }
            None => return Err(Error::Msg(format!("a tile has more than {MOST} kinds of surface"))),
        };
        out.of.push(id);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Place;

    fn mats() -> Mats {
        Mats { mat: vec!["Undefined".into(), "Soil".into(), "Grass".into()], sub: vec!["Undefined".into(), "Soft".into(), "Hard".into()] }
    }

    fn place(actor: &str) -> Place {
        Place { actor: actor.into(), at: [0.0; 3], rotate: [0.0; 3], scale: [1.0; 3] }
    }

    #[test]
    fn surface_material_is_the_game_s_name_and_unknown_rows_are_none() {
        let m: Mats = mats();
        assert_eq!(m.name([1, 0]), Some("Soil".to_string()));
        assert_eq!(m.name([1, 2]), Some("Soil:Hard".to_string()));
        assert_eq!(m.name([0, 0]), Some("Undefined".to_string()));
        assert_eq!(m.name([3, 0]), None);
        assert_eq!(m.name([1, 3]), None);
    }

    #[test]
    fn surface_the_game_s_config_names_its_materials() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut fs: Files = Files::folder(std::path::Path::new(&root)).unwrap();
        let m: Mats = read(&mut fs).unwrap();
        assert_eq!(m.name([7, 4]), Some("Stone:Heavy".to_string()));
        assert_eq!(m.name([2, 10]), Some("Grass:Moss".to_string()));
        assert_eq!(m.name([41, 53]), Some("DropItem:KeepAwayDrop".to_string()));
    }

    #[test]
    fn surface_names_come_from_the_config_lists() {
        let row = |s: &str| Node::Map(vec![("ComponentName".into(), Node::Str(s.into()))]);
        let doc: Node = Node::Map(vec![
            ("MaterialCollection".into(), Node::Arr(vec![row("Undefined"), row("Stone")])),
            ("SubMaterialCollection".into(), Node::Arr(vec![Node::Str("Undefined".into()), Node::Str("Heavy".into())])),
        ]);
        let m: Mats = from_config(&doc).unwrap();
        assert_eq!(m.name([1, 1]), Some("Stone:Heavy".to_string()));
        assert!(from_config(&Node::Map(Vec::new())).is_err());
    }

    #[test]
    fn surface_labels_name_owner_and_material_per_triangle() {
        let t: [[f32; 3]; 3] = [[0.0; 3]; 3];
        let g: Ground = Ground { tris: vec![t; 5], flags: vec![1; 5], of: vec![(0, 0), (2, 7), (4, 9)], mats: vec![None, Some([1, 0]), Some([2, 1]), Some([2, 1]), Some([9, 0])], ..Ground::default() };
        let mut p: Places = Places::new();
        p.insert(7, place("Npc_JabuJabu"));
        let m: Mats = mats();
        let l: Labels = label(&g, Ok(&m), &p).unwrap();
        let at = |i: usize| l.rows[l.of[i] as usize].clone();
        assert_eq!(l.of.len(), 5);
        assert_eq!(at(0), [None, None]);
        assert_eq!(at(1), [Some("Soil".to_string()), None]);
        assert_eq!(at(2), [Some("Grass:Soft".to_string()), Some("Npc_JabuJabu".to_string())]);
        assert_eq!(l.of[2], l.of[3]);
        assert_eq!(at(4), [None, None]);
        assert_eq!(l.rows.len(), 3);
        assert_eq!(l.note, None);
    }

    #[test]
    fn surface_without_material_names_says_why_and_keeps_the_owner() {
        let g: Ground = Ground { tris: vec![[[0.0; 3]; 3]], flags: vec![1], of: vec![(0, 7)], mats: vec![Some([1, 0])], ..Ground::default() };
        let mut p: Places = Places::new();
        p.insert(7, place("Obj_Lift"));
        let l: Labels = label(&g, Err("no pack"), &p).unwrap();
        assert_eq!(l.rows, vec![[None, Some("Obj_Lift".to_string())]]);
        assert!(l.note.unwrap().contains("no pack"));
    }
}
