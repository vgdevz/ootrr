use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::boss_souls::carrier::{self, Carrier};
use crate::boss_souls::chest::CONTENT;
use crate::boss_souls::{of_item, of_tag, Boss};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::msbt::Msbt;
use crate::pickup_pack::actor::{own_name_ref, pouch_file, ANIM_REF, MODEL_REF, NAME_REF, POUCH_REF};
use crate::pickup_pack::closure::local;
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, ACTOR_NAME, GAME_ACTOR_INFO, POUCH_INFO, ROW_ID, VARIATION};
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::silver_box::{self, MAX_NAME, QUIET, RUPEE_POUCH, TABLES};
use crate::soul_model::{actor_file, dress_figure_pack, dress_figure_row, figure_pose, info_file, Pose, Wear};
use crate::zs;

pub const PREFIX: &str = "TBox_Soul_";
pub const RUPEE_INFO: &str = "?Component/ModelInfo/Obj_Rupee_Green.engine__component__ModelInfo.bgyml";
pub const RUPEE_MODEL: &str = "Obj_Rupee";
pub const WEAR: Wear = Wear { info: RUPEE_INFO, model: RUPEE_MODEL, token: false };
pub const OUTSIDE: [&str; 2] = [NAME_REF, crate::pickup_pack::actor::AS_REF];

pub fn name(tag: &str) -> String {
    format!("{PREFIX}{tag}")
}

pub fn content(tag: &str) -> String {
    if of_tag(tag).is_some() {
        name(tag)
    } else {
        CONTENT.to_string()
    }
}

pub fn is(actor: &str) -> bool {
    actor.strip_prefix(PREFIX).is_some_and(|t| of_tag(t).is_some())
}

pub fn anim_file(name: &str) -> String {
    format!("Component/AnimationParam/{name}.engine__component__AnimationParam.bgyml")
}

pub fn shows(c: Carrier) -> bool {
    c == Carrier::Chest || carrier::shown(c)
}

/// The souls whose chest content the build makes: the ones the seed shows in a chest or a carrier,
/// and in an Archipelago build every soul the mailbox can hand over from another world
/// (crate::ap::mailbox::soul shows that content).
pub fn wanted(d: &Data, seed: &SeedFile) -> BS<&'static str> {
    let mut out: BS<&'static str> = seed
        .placements
        .iter()
        .filter_map(|(loc, item)| {
            let b: &Boss = of_item(item)?;
            carrier::of(d, loc).filter(|c| shows(*c)).map(|_| b.tag)
        })
        .collect();
    out.extend(crate::slice::data::extra_dungeon_items().into_iter().filter_map(|(i, _)| match i {
        crate::gift_keys::Item::Soul(t) => Some(t),
        _ => None,
    }));
    out
}

fn refs(y: &Byml) -> Vec<(String, String)> {
    let Some(Node::Map(c)) = y.root.get("Components") else {
        return Vec::new();
    };
    c.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect()
}

fn inner(r: &str) -> Option<&str> {
    r.strip_prefix('?')
}

pub fn clone_pack(raw: &[u8], quiet: &[u8], tag: &str, p: &Pose) -> Res<Vec<u8>> {
    let n: String = name(tag);
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let from: String = actor_file(CONTENT);
    let mut y: Byml = Byml::parse(&sarc::get(&es, &from).ok_or_else(|| E::Msg(format!("boss souls: {CONTENT} has no actor parameter file")))?.data)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or_else(|| E::Msg(format!("boss souls: {CONTENT} has no components")))?;
    let at: String = c.get(ANIM_REF).and_then(Node::as_str).and_then(inner).map(str::to_string).ok_or_else(|| E::Msg(format!("boss souls: {CONTENT} names no animation list")))?;
    let anims: Vec<u8> = sarc::get(&es, &at).ok_or_else(|| E::Msg(format!("boss souls: {CONTENT} lacks its animation list")))?.data.clone();
    c.set(NAME_REF, Node::Str(own_name_ref(&n)));
    c.set(ANIM_REF, Node::Str(format!("?{}", anim_file(&n))));
    c.set(POUCH_REF, Node::Str(local(&pouch_file(&n))));
    es.retain(|e| e.name != from && e.name != at && e.name != RUPEE_POUCH);
    sarc::set(&mut es, &actor_file(&n), y.write()?);
    sarc::set(&mut es, &anim_file(&n), anims);
    sarc::set(&mut es, &pouch_file(&n), silver_box::pouch(quiet, &n)?);
    let dressed: Vec<u8> = dress_figure_pack(&sarc::write(&es)?, &n, tag, p, &WEAR)?;
    let mut out: Vec<sarc::Entry> = sarc::parse(&dressed)?;
    let old: &str = inner(RUPEE_INFO).unwrap_or(RUPEE_INFO);
    out.retain(|e| e.name != old);
    sarc::write(&out)
}

fn variations(p: &Pose) -> Node {
    let list: Vec<Node> = p
        .variations
        .as_arr()
        .unwrap_or(&[])
        .iter()
        .map(|v| {
            let mut m: Node = v.clone();
            if m.get("Frame").is_none() {
                m.set("Frame", Node::F32(0.0));
            }
            if m.get("IsPlay").is_none() {
                m.set("IsPlay", Node::Bool(true));
            }
            m
        })
        .collect();
    Node::Arr(list)
}

pub fn add_rows(tables: &mut [Vec<u8>; 3], tag: &str, p: &Pose) -> Res<()> {
    let n: String = name(tag);
    for (i, t) in TABLES.iter().enumerate() {
        let mut y: Byml = Byml::parse(&tables[i])?;
        let mut r: Node = rows::need(&y, CONTENT, t)?.clone();
        r.set(ROW_ID, Node::Str(n.clone()));
        if *t == ACTOR_INFO {
            r.set(ACTOR_NAME, Node::Str(n.clone()));
        }
        if *t == GAME_ACTOR_INFO {
            r.set(VARIATION, variations(p));
        }
        if *t == POUCH_INFO {
            silver_box::quiet_row(&mut r);
        }
        rows::insert(&mut y, r)?;
        tables[i] = y.write()?;
    }
    tables[0] = dress_figure_row(&tables[0], &n, tag, p, &WEAR)?;
    Ok(())
}

pub fn put_texts(m: &mut Msbt, tag: &str) -> Res<()> {
    let b: &Boss = of_tag(tag).ok_or_else(|| E::Msg(format!("boss souls: {tag} is not a boss soul")))?;
    silver_box::put_text(m, &name(tag), &b.shown(), b.text)
}

pub fn fresh(n: &str) -> [String; 4] {
    [actor_file(n), anim_file(n), info_file(n), pouch_file(n)]
}

pub fn stage(rf: &mut Romfs, base: &P, tags: &BS<&'static str>) -> Res<Vec<String>> {
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let (mut rst, mut tables, dicts): (Rst, [Vec<u8>; 3], [Option<u32>; 3]) = silver_box::open_state(rf, base)?;
    let vz: Vec<u8> = rf.read(&pack_of(CONTENT))?;
    let vanilla: Vec<u8> = rf.zs.decompress(&vz)?;
    let peers: Vec<(String, usize)> = sarc::parse(&vanilla)?.into_iter().map(|e| (e.name, e.data.len())).collect();
    let quiet: Vec<u8> = silver_box::quiet_of(&rf.read_zs(&pack_of(QUIET))?)?;
    let mut made: Vec<String> = Vec::new();
    for tag in tags {
        let b: &Boss = of_tag(tag).ok_or_else(|| E::Msg(format!("boss souls: {tag} is not a boss soul")))?;
        let n: String = name(tag);
        if n.len() > MAX_NAME {
            return Err(E::Msg(format!("boss souls: the chest content name {n} is too long")));
        }
        let p: Pose = figure_pose(rf, base, &mut rst, &tables[0], b)?;
        let raw: Vec<u8> = clone_pack(&vanilla, &quiet, tag, &p)?;
        silver_box::record_pack(&mut rst, base, &peers, &n, &raw, zs::dict_of(&vz), &fresh(&n))?;
        add_rows(&mut tables, tag, &p)?;
        made.push(n);
    }
    silver_box::save_state(base, &rst, &tables, &dicts)?;
    Ok(made)
}

pub fn check(rf: &mut Romfs, base: &P, names: &[String]) -> Res<()> {
    silver_box::check_quiet_packs(rf, base, names, &|rst: &Rst, es: &[sarc::Entry], y: &Byml, n: &str| {
        let have: Vec<(String, String)> = refs(y);
        for (k, v) in [(MODEL_REF, format!("?{}", info_file(n))), (ANIM_REF, format!("?{}", anim_file(n)))] {
            if !have.iter().any(|(hk, hv)| hk == k && hv == &v) {
                return Err(E::Msg(format!("boss souls: {n} does not name its own {k}")));
            }
        }
        for (k, v) in &have {
            if let Some(f) = inner(v).filter(|_| !OUTSIDE.contains(&k.as_str())) {
                if sarc::get(es, f).is_none() {
                    return Err(E::Msg(format!("boss souls: {n} names {f}, which its pack lacks")));
                }
            }
        }
        for path in [anim_file(n), info_file(n)] {
            if rst.get(&path).is_none() {
                return Err(E::Msg(format!("boss souls: {path} has no size table entry")));
            }
        }
        Ok(())
    })
}

pub fn report(names: &[String]) -> String {
    format!("Boss souls in chests and at gifts rise and are held up as a small figure of the boss, through their own chest content actors: {}. Each is its own pouch item that adds nothing, and its get window names the soul.", names.join(", "))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::boss_souls::BOSSES;
    use crate::pickup_pack::actor::POUCH_ACTOR;
    use crate::pickup_pack::closure::work;
    use crate::pickup_pack::rows::{DEAL, QUIET_DEAL};
    use crate::slice::silver_box::{CATEGORY, GET_TYPE, KEY_ITEM};
    use crate::soul_model::{figure_anim, pose_file, VARIATIONS};

    #[test]
    fn every_boss_gets_a_short_own_chest_content() {
        for b in &BOSSES {
            let c: String = content(b.tag);
            assert_eq!(c, format!("TBox_Soul_{}", b.tag));
            assert!(c.len() <= MAX_NAME, "{c}");
            assert!(is(&c));
        }
        assert_eq!(content("Nobody"), CONTENT);
        assert!(!is("TBox_Soul_Nobody") && !is(CONTENT));
        assert_eq!(crate::slice::treasure::view_of(&name("Gohma")), crate::slice::treasure::view_of(CONTENT));
    }

    fn text<'a>(y: &'a Byml, k: &str) -> Option<&'a str> {
        y.root.get("Components").and_then(|c| c.get(k)).and_then(Node::as_str)
    }

    fn projects(n: Option<&Node>) -> Vec<String> {
        n.and_then(Node::as_arr).unwrap_or(&[]).iter().filter_map(|e| e.get("ModelProjectName").and_then(Node::as_str)).map(str::to_string).collect()
    }

    #[test]
    fn the_real_clones_read_back_as_figures_and_leave_the_green_rupee_alone() {
        let r: PB = ootrr_game::test_romfs::path();
        if !r.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
            return;
        }
        let base: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_souls_tbox");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let tags: BS<&'static str> = BOSSES.iter().map(|b| b.tag).collect();
        let made: Vec<String> = stage(&mut rf, &base, &tags).unwrap();
        assert_eq!(made.len(), 9);
        check(&mut rf, &base, &made).unwrap();
        let vanilla: Vec<u8> = rf.read_zs(&pack_of(CONTENT)).unwrap();
        let vanilla_es: Vec<sarc::Entry> = sarc::parse(&vanilla).unwrap();
        let table: Vec<u8> = rf.read_zs(ACTOR_INFO).unwrap();
        let built: Vec<Byml> = TABLES.iter().map(|t| Byml::parse(&rf.zs.decompress(&fs::read(base.join(t)).unwrap()).unwrap()).unwrap()).collect();
        let old: Vec<Byml> = TABLES.iter().map(|t| rf.read_byml(t).unwrap()).collect();
        for (i, t) in TABLES.iter().enumerate() {
            assert_eq!(rows::find(&built[i], CONTENT), rows::find(&old[i], CONTENT), "{t}");
            assert_eq!(built[i].root.as_arr().unwrap().len(), old[i].root.as_arr().unwrap().len() + 9, "{t}");
        }
        assert!(!base.join(pack_of(CONTENT)).exists());
        for b in &BOSSES {
            let n: String = name(b.tag);
            let p: Pose = crate::soul_model::read_pose(&rf.read_zs(&crate::soul_model::dict_pack(b.dict)).unwrap(), &table, b).unwrap();
            assert!(base.join(pose_file(&figure_anim(b.tag))).is_file(), "{n}");
            let raw: Vec<u8> = rf.zs.decompress(&fs::read(base.join(pack_of(&n))).unwrap()).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
            assert!(sarc::get(&es, &actor_file(CONTENT)).is_none() && sarc::get(&es, RUPEE_INFO.trim_start_matches('?')).is_none(), "{n}");
            let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(&n)).unwrap().data).unwrap();
            let v: Byml = Byml::parse(&sarc::get(&vanilla_es, &actor_file(CONTENT)).unwrap().data).unwrap();
            assert_eq!(y.root.get("$parent"), v.root.get("$parent"), "{n}");
            assert_eq!(text(&y, POUCH_REF), Some(local(&pouch_file(&n)).as_str()), "{n}");
            assert!(sarc::get(&es, RUPEE_POUCH).is_none(), "{n}");
            let q: Byml = Byml::parse(&sarc::get(&es, &pouch_file(&n)).unwrap().data).unwrap();
            assert_eq!(q.root.get(POUCH_ACTOR).and_then(Node::as_str), Some(work(&actor_file(&n)).as_str()), "{n}");
            assert_eq!(q.root.get("Category"), Some(&Node::U32(crate::flags::hash_name(KEY_ITEM))), "{n}");
            assert!(q.root.get(GET_TYPE).is_none(), "{n}");
            for k in ["ASRef", "ASInfoRef"] {
                assert_eq!(text(&y, k), text(&v, k), "{n} {k}");
            }
            assert_eq!(text(&y, NAME_REF), Some(own_name_ref(&n).as_str()));
            let info: Byml = Byml::parse(&sarc::get(&es, &info_file(&n)).unwrap().data).unwrap();
            assert_eq!(info.root.get("FmdbName").and_then(Node::as_str), Some(p.fmdb.as_str()), "{n}");
            assert_eq!(info.root.get("ModelProjectName").and_then(Node::as_str), Some(p.project.as_str()), "{n}");
            assert_eq!(info.root.get(VARIATIONS), Some(&p.variations), "{n}");
            let anim: Byml = Byml::parse(&sarc::get(&es, &anim_file(&n)).unwrap().data).unwrap();
            let list: Vec<String> = projects(anim.root.get("AnimationResources"));
            assert!(list.contains(&figure_anim(b.tag)) && !list.iter().any(|a| a == "Item_Common_Animation"), "{n} {list:?}");
            assert!(p.anims.iter().all(|a| list.contains(a)), "{n} {list:?}");
            let row: &Node = rows::find(&built[0], &n).unwrap();
            assert_eq!(row.get("FmdbName").and_then(Node::as_str), Some(p.fmdb.as_str()), "{n}");
            assert!(row.get(crate::soul_model::FMAB_ROW).is_none() && row.get("ELinkUserName").is_none(), "{n}");
            assert_eq!(row.get(ACTOR_NAME).and_then(Node::as_str), Some(n.as_str()), "{n}");
            assert!(projects(row.get("AnimationResources")).contains(&figure_anim(b.tag)), "{n}");
            let game: &Node = rows::find(&built[1], &n).unwrap();
            let fmabs: Vec<&str> = game.get(VARIATION).and_then(Node::as_arr).unwrap().iter().filter_map(|x| x.get("Fmab").and_then(Node::as_str)).collect();
            let want: Vec<&str> = p.variations.as_arr().unwrap().iter().filter_map(|x| x.get("Fmab").and_then(Node::as_str)).collect();
            assert_eq!(fmabs, want, "{n}");
            let mut pouch: Node = rows::find(&built[2], &n).unwrap().clone();
            assert_eq!(pouch.get(DEAL).and_then(Node::as_str), Some(QUIET_DEAL), "{n}");
            assert_eq!(pouch.get(CATEGORY).and_then(Node::as_str), Some(KEY_ITEM), "{n}");
            let mut want: Node = rows::find(&old[2], CONTENT).unwrap().clone();
            silver_box::quiet_row(&mut want);
            pouch.set(ROW_ID, Node::Str(CONTENT.to_string()));
            assert_eq!(pouch, want, "{n}");
        }
        assert!(stage(&mut rf, &base, &BS::new()).unwrap().is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
