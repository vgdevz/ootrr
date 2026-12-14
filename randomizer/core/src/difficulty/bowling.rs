use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::qol::Have;
use crate::pickup_pack::sizes;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const PACK: &str = "Pack/Actor/Obj_HrlCity_Shop_MovingObstacle_A_01.pack.zs";
pub const GRAPH: &str = "AI/Obj_HrlCity_Shop_MovingObstacle_A_01.root.ainb";
pub const CHEMICAL: &str = "Component/ChemicalParam/Obj_ContactOnly.game__component__ChemicalParam.bgyml";
pub const OWN: &str = "Component/ChemicalParam/OotrrBowlingObstacle.game__component__ChemicalParam.bgyml";
pub const ACTOR: &str = "Actor/Obj_HrlCity_Shop_MovingObstacle_A_01.engine__actor__ActorParam.bgyml";
pub const PACK_B: &str = "Pack/Actor/Obj_HrlCity_Shop_MovingObstacle_B_01.pack.zs";
pub const ACTOR_B: &str = "Actor/Obj_HrlCity_Shop_MovingObstacle_B_01.engine__actor__ActorParam.bgyml";
pub const PARTS: &str = "Components";
pub const REF: &str = "ChemicalRef";
pub const DAMAGED: &str = "QueryGetLastAttackerInfoFromExternalDamageCalculator";
pub const INPUT: &str = "Input";
pub const BOOL: usize = 1;
pub const OBJECT: &str = "Object";
pub const BURN: &str = "RequestDeathIfBurned";
pub const BLAST: &str = "RequestDeathIfExploded";
pub const NOTE: &str = "The breakable obstacles in the Bombchu Bowling lanes can't be broken any more: Bombchus, bombs, fire and swords leave them standing, so you have to steer around them. Idea by Sabriel.";

pub fn patch_graph(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let hits: Vec<usize> = a.find_els(DAMAGED);
    let mut gates: Vec<usize> = Vec::new();
    for i in 0..a.params.len() {
        if a.el_type(i) == 7 && a.find_in(i, BOOL, INPUT).and_then(|g| a.input(BOOL, g)).is_some_and(|x| hits.contains(&(x.src as usize))) {
            gates.push(i);
        }
    }
    if gates.is_empty() {
        return Err(Error::Format("bowling grass: the obstacle graph has no damage check"));
    }
    for i in gates {
        a.force_bool(i, INPUT, false)?;
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if !audit(&back).is_empty() || !check(&back) {
        return Err(Error::Format("bowling grass: the patched graph does not read back"));
    }
    Ok(out)
}

pub fn check(a: &Ainb) -> bool {
    let hits: Vec<usize> = a.find_els(DAMAGED);
    !hits.is_empty() && (0..a.params.len()).all(|i| a.el_type(i) != 7 || !a.find_in(i, BOOL, INPUT).and_then(|g| a.input(BOOL, g)).is_some_and(|x| hits.contains(&(x.src as usize))))
}

pub fn patch_chemical(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut(OBJECT).and_then(|o| o.as_arr_mut()).ok_or(Error::Format("bowling grass: the chemical file has no object list"))?;
    let o: &mut Node = list.first_mut().ok_or(Error::Format("bowling grass: the chemical file has an empty object list"))?;
    if o.get(BURN) != Some(&Node::Bool(true)) || o.get(BLAST) != Some(&Node::Bool(true)) {
        return Err(Error::Format("bowling grass: the chemical file is not the one expected"));
    }
    o.set(BURN, Node::Bool(false));
    o.set(BLAST, Node::Bool(false));
    let out: Vec<u8> = y.write()?;
    if out.len() != raw.len() {
        return Err(Error::Format("bowling grass: the chemical file changed size"));
    }
    Ok(out)
}

pub fn patch_actor(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let c: &mut Node = y.root.get_mut(PARTS).ok_or(Error::Format("bowling grass: the obstacle has no component list"))?;
    if c.get(REF).and_then(|v| v.as_str()) != Some(format!("?{CHEMICAL}").as_str()) {
        return Err(Error::Format("bowling grass: the obstacle does not use the shared chemical file"));
    }
    c.set(REF, Node::Str(format!("?{OWN}")));
    y.write()
}

pub fn patch_entries(es: &mut Vec<Entry>) -> Res<usize> {
    if sarc::get(es, OWN).is_some() {
        return Err(Error::Format("bowling grass: the obstacle pack already has its own chemical file"));
    }
    let shared: Vec<u8> = sarc::get(es, CHEMICAL).map(|e| e.data.clone()).ok_or(Error::Format("bowling grass: the obstacle pack is missing a file"))?;
    let mut n: usize = 0;
    for e in es.iter_mut() {
        if e.name == GRAPH {
            e.data = patch_graph(&e.data)?;
            n += 1;
        } else if e.name == ACTOR {
            e.data = patch_actor(&e.data)?;
            n += 1;
        }
    }
    if n != 2 {
        return Err(Error::Format("bowling grass: the obstacle pack is missing a file"));
    }
    es.push(Entry { name: OWN.to_string(), data: patch_chemical(&shared)? });
    Ok(n + 1)
}

pub fn patch_plain(es: &mut Vec<Entry>) -> Res<()> {
    if sarc::get(es, OWN).is_some() {
        return Err(Error::Format("bowling grass: the second obstacle pack already has its own chemical file"));
    }
    let shared: Vec<u8> = sarc::get(es, CHEMICAL).map(|e| e.data.clone()).ok_or(Error::Format("bowling grass: the second obstacle pack is missing a file"))?;
    let e: &mut Entry = es.iter_mut().find(|e| e.name == ACTOR_B).ok_or(Error::Format("bowling grass: the second obstacle pack is missing a file"))?;
    e.data = patch_actor(&e.data)?;
    es.push(Entry { name: OWN.to_string(), data: patch_chemical(&shared)? });
    Ok(())
}

pub fn size(rf: &mut Romfs, t: &mut Rst) -> Res<()> {
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(PACK)?)?;
    let e: &Entry = sarc::get(&es, CHEMICAL).ok_or(Error::Format("bowling grass: the obstacle pack is missing a file"))?;
    let peers: Vec<(String, usize)> = vec![(e.name.clone(), e.data.len())];
    let n: u32 = sizes::file_size(t, &peers, OWN, e.data.len())?;
    t.set_size(OWN, n)?;
    Ok(())
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let z: Vec<u8> = match have(PACK) {
        Some(b) => b,
        None => rf.read(PACK)?,
    };
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let mut es: Vec<Entry> = sarc::parse(&raw)?;
    patch_entries(&mut es)?;
    let out: Vec<u8> = sarc::write(&es)?;
    let zb: Vec<u8> = match have(PACK_B) {
        Some(b) => b,
        None => rf.read(PACK_B)?,
    };
    let rawb: Vec<u8> = rf.zs.decompress(&zb)?;
    let mut eb: Vec<Entry> = sarc::parse(&rawb)?;
    patch_plain(&mut eb)?;
    let outb: Vec<u8> = sarc::write(&eb)?;
    Ok(vec![
        Out { path: PACK.to_string(), old: raw.len(), new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? },
        Out { path: PACK_B.to_string(), old: rawb.len(), new: outb.len(), z: zs::compress_raw(&outb, zs::dict_of(&zb))? },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        Romfs::open(&p).ok()
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn a_bad_graph_is_refused() {
        assert!(patch_graph(b"not a graph").is_err());
    }

    #[test]
    fn a_bad_chemical_file_is_refused() {
        assert!(patch_chemical(b"not a file").is_err());
        let y: Byml = Byml { root: Node::Map(vec![(OBJECT.to_string(), Node::Arr(vec![Node::Map(vec![(BURN.to_string(), Node::Bool(false)), (BLAST.to_string(), Node::Bool(true))])]))]), version: 7, big: false };
        assert!(patch_chemical(&y.write().unwrap()).is_err());
    }

    #[test]
    fn the_chemical_flags_are_turned_off_and_nothing_else() {
        let obj: Node = Node::Map(vec![("Name".to_string(), Node::Str("x".to_string())), (BURN.to_string(), Node::Bool(true)), (BLAST.to_string(), Node::Bool(true)), ("Other".to_string(), Node::Bool(true))]);
        let y: Byml = Byml { root: Node::Map(vec![(OBJECT.to_string(), Node::Arr(vec![obj]))]), version: 7, big: false };
        let out: Vec<u8> = patch_chemical(&y.write().unwrap()).unwrap();
        let back: Byml = Byml::parse(&out).unwrap();
        let o: &Node = &back.root.get(OBJECT).unwrap().as_arr().unwrap()[0];
        assert_eq!(o.get(BURN), Some(&Node::Bool(false)));
        assert_eq!(o.get(BLAST), Some(&Node::Bool(false)));
        assert_eq!(o.get("Other"), Some(&Node::Bool(true)));
        assert_eq!(o.get("Name"), Some(&Node::Str("x".to_string())));
    }

    #[test]
    fn only_the_obstacle_pack_changes_and_it_gets_its_own_chemical_file() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), 2);
        assert_eq!(outs[0].path, PACK);
        assert_eq!(outs[1].path, PACK_B);
        assert!(outs[0].new > outs[0].old && outs[1].new > outs[1].old, "each pack grows by the obstacle's own file");
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap();
        let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs[0].z).unwrap()).unwrap();
        assert_eq!(was.len() + 1, now.len());
        let mut changed: Vec<String> = now.iter().filter(|n| sarc::get(&was, &n.name).is_none_or(|w| w.data != n.data)).map(|n| n.name.clone()).collect();
        changed.sort();
        let mut want: Vec<String> = vec![GRAPH.to_string(), ACTOR.to_string(), OWN.to_string()];
        want.sort();
        assert_eq!(changed, want);
        assert_eq!(sarc::get(&now, CHEMICAL).map(|e| &e.data), sarc::get(&was, CHEMICAL).map(|e| &e.data), "the shared chemical file stays vanilla");
        let own: Byml = Byml::parse(&sarc::get(&now, OWN).unwrap().data).unwrap();
        let o: &Node = &own.root.get(OBJECT).unwrap().as_arr().unwrap()[0];
        assert_eq!((o.get(BURN), o.get(BLAST)), (Some(&Node::Bool(false)), Some(&Node::Bool(false))));
        let shared: Byml = Byml::parse(&sarc::get(&was, CHEMICAL).unwrap().data).unwrap();
        let mut same: Byml = own.clone();
        let s: &mut Node = &mut same.root.get_mut(OBJECT).unwrap().as_arr_mut().unwrap()[0];
        s.set(BURN, Node::Bool(true));
        s.set(BLAST, Node::Bool(true));
        assert_eq!(same, shared, "the own file is the shared one with the two flags off");
        let a: Byml = Byml::parse(&sarc::get(&now, ACTOR).unwrap().data).unwrap();
        assert_eq!(a.root.get(PARTS).and_then(|c| c.get(REF)).and_then(|v| v.as_str()), Some(format!("?{OWN}").as_str()));
        let mut back: Byml = a.clone();
        back.root.get_mut(PARTS).unwrap().set(REF, Node::Str(format!("?{CHEMICAL}")));
        assert_eq!(back, Byml::parse(&sarc::get(&was, ACTOR).unwrap().data).unwrap(), "only the chemical reference changes in the actor");
        let g: Ainb = Ainb::parse(&sarc::get(&now, GRAPH).unwrap().data).unwrap();
        assert!(check(&g) && audit(&g).is_empty());
        let w: Ainb = Ainb::parse(&sarc::get(&was, GRAPH).unwrap().data).unwrap();
        assert!(!check(&w));
        assert_eq!(g.find_els("OneShotDeathRequestDeath").len(), w.find_els("OneShotDeathRequestDeath").len());
    }

    #[test]
    fn the_second_obstacle_kind_in_the_alley_gets_the_same_own_file_and_nothing_else_changes() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(PACK_B).unwrap()).unwrap();
        let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs[1].z).unwrap()).unwrap();
        let mut changed: Vec<String> = now.iter().filter(|n| sarc::get(&was, &n.name).is_none_or(|w| w.data != n.data)).map(|n| n.name.clone()).collect();
        changed.sort();
        let mut want: Vec<String> = vec![ACTOR_B.to_string(), OWN.to_string()];
        want.sort();
        assert_eq!(changed, want);
        assert!(!was.iter().any(|e| e.name.starts_with("AI/")), "the second kind has no graph to edit");
        let first: Vec<Entry> = sarc::parse(&rf.zs.decompress(&outs[0].z).unwrap()).unwrap();
        assert_eq!(sarc::get(&now, OWN).map(|e| &e.data), sarc::get(&first, OWN).map(|e| &e.data), "both packs hold one identical own file");
        let a: Byml = Byml::parse(&sarc::get(&now, ACTOR_B).unwrap().data).unwrap();
        let mut back: Byml = a.clone();
        back.root.get_mut(PARTS).unwrap().set(REF, Node::Str(format!("?{CHEMICAL}")));
        assert_eq!(back, Byml::parse(&sarc::get(&was, ACTOR_B).unwrap().data).unwrap(), "only the chemical reference changes in the actor");
        let mut kinds: Vec<(String, usize)> = Vec::new();
        for f in rf.list("Banc").unwrap().into_iter().filter(|f| f.ends_with(".bcett.byml.zs")) {
            let y: Byml = rf.read_byml(&f).unwrap();
            let n: usize = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]).iter().filter(|a| a.get("Gyaml").and_then(|g| g.as_str()).is_some_and(|g| g.starts_with("Obj_HrlCity_Shop_MovingObstacle_"))).count();
            if n > 0 {
                kinds.push((f, n));
            }
        }
        assert_eq!(kinds, vec![("Banc/Market/Market_Child_Static.bcett.byml.zs".to_string(), 19)], "both obstacle kinds stand in the child Market only, 17 and 2");
    }

    #[test]
    fn every_pack_that_holds_the_shared_chemical_file_keeps_it_vanilla() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        let mut held: usize = 0;
        let mut first: Option<Vec<u8>> = None;
        for p in rf.list("Pack").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs")) {
            let raw: Vec<u8> = match outs.iter().find(|x| x.path == p) {
                Some(x) => rf.zs.decompress(&x.z).unwrap(),
                None => rf.read_zs(&p).unwrap(),
            };
            let es: Vec<Entry> = sarc::parse(&raw).unwrap();
            assert!(sarc::get(&es, OWN).is_none() || p == PACK || p == PACK_B, "{p} holds the obstacle's own file");
            if let Some(e) = sarc::get(&es, CHEMICAL) {
                held += 1;
                match &first {
                    Some(f) => assert_eq!(f, &e.data, "{p}"),
                    None => first = Some(e.data.clone()),
                }
            }
        }
        assert!(held >= 30, "{held}");
        let mut t: Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert!(t.get(OWN).is_none());
        size(&mut rf, &mut t).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap();
        let len: u32 = sarc::get(&es, CHEMICAL).unwrap().data.len() as u32;
        assert!(t.get(OWN).is_some_and(|n| n > len && Some(n) >= t.get(CHEMICAL)), "{:?} {:?}", t.get(OWN), t.get(CHEMICAL));
    }
}
