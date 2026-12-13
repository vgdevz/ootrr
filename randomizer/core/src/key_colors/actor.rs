use std::path::{Path as P, PathBuf as PB};

use super::look::{self, model};
use super::{ring, Colors};
use crate::byml::{Byml, Node};
use crate::dungeon_packs::{Kind, Pack};
use crate::dungeon_text::NAMES;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::gift_keys::SMALL_KEY_SHOWN;
use crate::msbt::{self, Msbt};
use crate::pickup_pack::actor::MODEL_REF;
use crate::pickup_pack::build::pool_of;
use crate::pickup_pack::closure::{actor_file, chain, local, norm, Pool, COMPONENTS};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, PACK_DICT};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{edit_staged, Out};
use crate::zs;

pub const PROJECT: &str = "ModelProjectName";
pub const TEXTS: [&str; 4] = ["Name", "Caption", "GetMessage", "GetCaption"];
const TABLES: [&str; 3] = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Twin {
    pub from: &'static str,
    pub name: String,
    pub pack: Pack,
    pub project: String,
}

pub fn twins(c: Colors) -> Vec<Twin> {
    let mut out: Vec<Twin> = Vec::new();
    for (p, _) in c.painted() {
        let Some(project) = c.item(p) else { continue };
        out.push(Twin { from: p.kind.vanilla(), name: project.clone(), pack: p, project: project.clone() });
        out.extend(c.held(p).map(|name| Twin { from: SMALL_KEY_SHOWN, name, pack: p, project: project.clone() }));
    }
    out
}

fn info_path(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn info(rf: &mut Romfs, p: Pack, project: &str) -> Res<Entry> {
    let from: &str = p.kind.vanilla();
    let name: String = project.to_string();
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(from))?)?;
    let e: &Entry = sarc::get(&es, &info_path(from)).ok_or_else(|| E::Msg(format!("key colours: the {from} pack has no model info")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    for k in ["FmdbName", PROJECT] {
        if y.root.get(k).and_then(|v| v.as_str()) != Some(model(p.kind)) {
            return Err(E::Msg(format!("key colours: {from} shows another model, the game files differ")));
        }
    }
    y.root.set(PROJECT, Node::Str(name.clone()));
    Ok(Entry { name: info_path(&name), data: y.write()? })
}

pub fn wear(es: &mut Vec<Entry>, actor: &str, kind: Kind, info: &Entry) -> Res<()> {
    let bad = |what: &str| E::Msg(format!("key colours: {actor} {what}"));
    let p: Pool = pool_of(&[es.clone()])?;
    let file: String = chain(&p, actor)?.comps.get(MODEL_REF).and_then(|r| norm(r)).ok_or_else(|| bad("has no model"))?;
    if p.byml(&file)?.root.get(PROJECT).and_then(|v| v.as_str()) != Some(model(kind)) {
        return Err(bad("does not show the key model"));
    }
    let at: String = actor_file(actor);
    let mut y: Byml = p.byml(&at)?;
    let c: &mut Node = y.root.get_mut(COMPONENTS).ok_or_else(|| bad("has no components"))?;
    c.set(MODEL_REF, Node::Str(local(&info.name)));
    sarc::set(es, &at, y.write()?);
    sarc::set(es, &info.name, info.data.clone());
    Ok(())
}

pub fn renamed(src: &[Entry], from: &str, name: &str) -> Res<Vec<Entry>> {
    let (old, new): (String, String) = (actor_file(from), actor_file(name));
    let mut es: Vec<Entry> = src.to_vec();
    let e: &mut Entry = es.iter_mut().find(|e| e.name == old).ok_or_else(|| E::Msg(format!("key colours: the {from} pack has no {old}")))?;
    e.name = new;
    Ok(es)
}

pub fn twin(src: &[Entry], t: &Twin, info: &Entry) -> Res<Vec<Entry>> {
    let mut es: Vec<Entry> = renamed(src, t.from, &t.name)?;
    wear(&mut es, &t.name, t.pack.kind, info)?;
    Ok(es)
}

pub fn tint_row(r: &mut Node, kind: Kind, project: &str) -> Res<()> {
    if r.get(PROJECT).and_then(|v| v.as_str()) != Some(model(kind)) {
        return Err(E::Msg(format!("key colours: the actor row {} names another model", rows::id(r).unwrap_or(""))));
    }
    r.set(PROJECT, Node::Str(project.to_string()));
    if project.starts_with(super::ITEM_RING) {
        ring::row(r)?;
    }
    Ok(())
}

pub fn tint_named(y: &mut Byml, name: &str, kind: Kind, project: &str) -> Res<()> {
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("key colours: the actor table is not a row list"))?;
    let r: &mut Node = list.iter_mut().find(|r| rows::id(r) == Some(name)).ok_or_else(|| E::Msg(format!("key colours: {name} has no actor row")))?;
    tint_row(r, kind, project)
}

pub fn add_row(y: &mut Byml, table: &str, t: &Twin) -> Res<()> {
    if rows::find(y, &t.name).is_some() {
        return Err(E::Msg(format!("key colours: {} already has a row in {table}", t.name)));
    }
    let mut r: Node = rows::pouch_row(rows::need(y, t.from, table)?, &t.name);
    if table == ACTOR_INFO {
        tint_row(&mut r, t.pack.kind, &t.project)?;
    }
    rows::insert(y, r)?;
    Ok(())
}

pub fn add_texts(raw: &[u8], c: Colors) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &Entry = sarc::get(&es, NAMES).ok_or_else(|| E::Msg(format!("key colours: the language archive has no {NAMES}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    for kind in [Kind::Small, Kind::Boss].into_iter().filter(|k| c.on(*k)) {
        for t in TEXTS {
            let Some(v) = m.raw(&format!("{}_{t}", kind.vanilla())).map(|b| b.to_vec()) else { continue };
            for n in c.painted().into_iter().filter(|(p, _)| p.kind == kind).filter_map(|(p, _)| c.item(p)) {
                m.add_raw(&format!("{n}_{t}"), v.clone())?;
            }
        }
    }
    sarc::set(&mut es, NAMES, m.write()?);
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, c: Colors) -> Res<()> {
    if !c.any() {
        return Ok(());
    }
    look::stage(rf, outs, c)?;
    let all: Vec<Twin> = twins(c);
    for t in &all {
        let info: Entry = info(rf, t.pack, &t.project)?;
        pack(rf, work, outs, t, Some(&info))?;
    }
    rows(rf, work, outs, &all)?;
    for l in crate::hints::languages(rf)? {
        edit_staged(rf, outs, work, &l, true, |raw| add_texts(raw, c))?;
    }
    Ok(())
}

pub fn pack(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, t: &Twin, info: Option<&Entry>) -> Res<()> {
    let base: PB = work.to_path_buf();
    let path: String = pack_of(&t.name);
    if rf.has(&path)? {
        return Err(E::Msg(format!("key colours: the game already ships {}", t.name)));
    }
    let src: String = pack_of(t.from);
    let id: u32 = dict_id(&rf.read(&src)?).unwrap_or(PACK_DICT);
    let first: Vec<Entry> = sarc::parse(&start(rf, Some(&base), &src)?)?;
    let es: Vec<Entry> = match info {
        Some(i) => twin(&first, t, i)?,
        None => renamed(&first, t.from, &t.name)?,
    };
    let raw: Vec<u8> = sarc::write(&es)?;
    outs.push(Out { path, old: 0, new: raw.len(), z: zs::compress_raw(&raw, Some(id))? });
    Ok(())
}

pub fn rows(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, all: &[Twin]) -> Res<()> {
    for table in TABLES {
        edit_staged(rf, outs, work, table, true, |raw| {
            let mut y: Byml = Byml::parse(raw)?;
            for t in all {
                add_row(&mut y, table, t)?;
            }
            y.write()
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickup_pack::closure::Chain;

    const ALL: Colors = Colors { small: true, boss: true, rings: 0 };

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn each_coloured_key_is_the_game_s_key_with_another_model() {
        let Some(mut rf) = real() else { return };
        for t in twins(ALL) {
            let src: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(t.from)).unwrap()).unwrap();
            let i: Entry = info(&mut rf, t.pack, &t.project).unwrap();
            let es: Vec<Entry> = twin(&src, &t, &i).unwrap();
            assert_eq!(es.len(), src.len() + 1, "{}", t.name);
            assert!(sarc::get(&es, &actor_file(t.from)).is_none());
            for e in src.iter().filter(|e| e.name != actor_file(t.from)) {
                assert_eq!(sarc::get(&es, &e.name).unwrap().data, e.data, "{} {}", t.name, e.name);
            }
            let (old, new): (Chain, Chain) = (chain(&pool_of(&[src]).unwrap(), t.from).unwrap(), chain(&pool_of(&[es.clone()]).unwrap(), &t.name).unwrap());
            let diff: Vec<&String> = new.comps.iter().filter(|(k, v)| old.comps.get(*k) != Some(*v)).map(|(k, _)| k).collect();
            assert_eq!(diff, [MODEL_REF], "{}", t.name);
            assert_eq!(old.comps.len(), new.comps.len());
            let y: Byml = Byml::parse(&sarc::get(&es, &i.name).unwrap().data).unwrap();
            assert_eq!(y.root.get(PROJECT).and_then(|v| v.as_str()), Some(t.project.as_str()));
            assert_eq!(y.root.get("FmdbName").and_then(|v| v.as_str()), Some(model(t.pack.kind)));
            assert!(twin(&es, &t, &i).is_err());
        }
    }

    #[test]
    fn the_rows_keep_the_game_s_identity() {
        let Some(mut rf) = real() else { return };
        for table in TABLES {
            let mut y: Byml = rf.read_byml(table).unwrap();
            let n: usize = y.root.as_arr().unwrap().len();
            for t in twins(ALL) {
                add_row(&mut y, table, &t).unwrap();
                assert!(add_row(&mut y, table, &t).is_err());
                let (old, new): (&Node, &Node) = (rows::need(&y, t.from, table).unwrap(), rows::need(&y, &t.name, table).unwrap());
                assert_eq!(old.get(rows::ACTOR_NAME), new.get(rows::ACTOR_NAME));
                let mut back: Node = new.clone();
                back.set(rows::ROW_ID, Node::Str(t.from.to_string()));
                if table == ACTOR_INFO {
                    assert_eq!(new.get(PROJECT).and_then(|v| v.as_str()), Some(t.project.as_str()));
                    back.set(PROJECT, Node::Str(model(t.pack.kind).to_string()));
                }
                assert_eq!(&back, old, "{table} {}", t.name);
            }
            assert!(rows::sorted(&y).unwrap());
            assert_eq!(y.root.as_arr().unwrap().len(), n + 22);
        }
    }

    #[test]
    fn a_ringed_dungeon_gets_keyring_twins_and_the_others_keep_their_keys() {
        let Some(mut rf) = real() else { return };
        let fire: Pack = Pack { kind: Kind::Small, dungeon: "FireTemple" };
        let rings: u8 = crate::key_colors::ring_bits(|d| d == "FireTemple");
        let plain: Vec<Twin> = twins(Colors { small: false, boss: false, rings });
        assert_eq!(plain.iter().map(|t| t.name.as_str()).collect::<Vec<&str>>(), ["Item_KeyRing_Fire", "Obj_HeldRing_Fire"]);
        assert!(plain.iter().all(|t| t.pack == fire && t.project == "Item_KeyRing_Fire"));
        let all: Vec<Twin> = twins(Colors { small: true, boss: false, rings });
        assert_eq!(all.len(), 16);
        assert!(all.iter().any(|t| t.name == "Item_SmallKey_Water") && !all.iter().any(|t| t.name == "Item_SmallKey_Fire"));
        let mut y: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        for t in &plain {
            add_row(&mut y, ACTOR_INFO, t).unwrap();
            let (old, new): (&Node, &Node) = (rows::need(&y, t.from, ACTOR_INFO).unwrap(), rows::need(&y, &t.name, ACTOR_INFO).unwrap());
            assert_eq!(new.get(PROJECT).and_then(|v| v.as_str()), Some("Item_KeyRing_Fire"));
            assert_eq!(new.get("FmdbName"), old.get("FmdbName"));
            assert_ne!(new.get("ModelAabbMax"), old.get("ModelAabbMax"));
            assert_eq!(old.get(rows::ACTOR_NAME), new.get(rows::ACTOR_NAME));
        }
    }

    #[test]
    fn every_language_names_the_coloured_keys_like_the_plain_ones() {
        let Some(mut rf) = real() else { return };
        for l in crate::hints::languages(&mut rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = add_texts(&raw, Colors { small: true, boss: false, rings: 0 }).unwrap();
            let es: Vec<Entry> = sarc::parse(&out).unwrap();
            let m: Msbt = msbt::parse(&sarc::get(&es, NAMES).unwrap().data).unwrap();
            assert!(m.raw("Item_SmallKey_Fire_GetMessage").is_some(), "{l}");
            for t in TEXTS {
                assert_eq!(m.raw(&format!("Item_SmallKey_Fire_{t}")), m.raw(&format!("Item_Dungeon_SmallKey_{t}")), "{l} {t}");
            }
            assert!(m.raw("Item_BossKey_Fire_GetMessage").is_none(), "{l}");
        }
    }
}
