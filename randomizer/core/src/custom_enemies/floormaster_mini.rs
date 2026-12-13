use std::fs;
use std::path::PathBuf as PB;

use super::leevers::{current, sized, Made};
use super::pack;
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::error::{Error, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, HEAP, ROW_ID};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_Floormaster_Little";
pub const CLASS: &str = "Enemy_C_FloormasterMini";
pub const ROOT: &str = "AI/Enemy_Floormaster_Little.action.root.ainb";
pub const ROOT_NEW: &str = "AI/Enemy_C_FloormasterMini.action.root.ainb";
pub const ATTACK: &str = "AI/Floormaster_Little.action.basicattack.module.ainb";
pub const ATTACK_NEW: &str = "AI/FloormasterMini.action.basicattack.module.ainb";
pub const MORPH: &str = "AI/Floormaster_Little.action.metamorphose.module.ainb";
pub const MORPH_NEW: &str = "AI/FloormasterMini.action.metamorphose.module.ainb";
pub const BRAIN: &str = "AI/Enemy_Floormaster_Little.brain.root.ainb";
pub const BRAIN_NEW: &str = "AI/Enemy_C_FloormasterMini.brain.root.ainb";
pub const PERC: &str = "Component/PerceptionReceiverParam/Enemy_Floormaster_Little.game__component__PerceptionReceiverParam.bgyml";
pub const PERC_NEW: &str = "Component/PerceptionReceiverParam/Enemy_C_FloormasterMini.game__component__PerceptionReceiverParam.bgyml";
pub const COMMON: &str = "GameParameter/EnemyCommonParam/Enemy_Floormaster_Little.game__enemy__EnemyCommonParam.bgyml";
pub const COMMON_NEW: &str = "GameParameter/EnemyCommonParam/Enemy_C_FloormasterMini.game__enemy__EnemyCommonParam.bgyml";
pub const GPT: &str = "GameParameter/GameParameterTable/Enemy_Floormaster_Little.engine__actor__GameParameterTable.bgyml";
pub const GPT_NEW: &str = "GameParameter/GameParameterTable/Enemy_C_FloormasterMini.engine__actor__GameParameterTable.bgyml";
pub const BSA: &str = "Component/BSAParam/Enemy_Floormaster_Little.game__component__BSAParam.bgyml";
pub const BSA_NEW: &str = "Component/BSAParam/Enemy_C_FloormasterMini.game__component__BSAParam.bgyml";
pub const ACTOR: &str = "Actor/Enemy_Floormaster_Little.engine__actor__ActorParam.bgyml";
pub const ACTOR_NEW: &str = "Actor/Enemy_C_FloormasterMini.engine__actor__ActorParam.bgyml";
pub const MAIN_KEY: &str = "ActionSlotMainAin";
pub const MAIN_OLD: &str = "Work/AI/Root/Enemy/Enemy_Floormaster_Little.action.root.ain";
pub const MAIN_NEW: &str = "Work/AI/Root/Enemy/Enemy_C_FloormasterMini.action.root.ain";
pub const BRAIN_KEY: &str = "BrainAinPath";
pub const BRAIN_OLD: &str = "Work/AI/Root/Enemy/Enemy_Floormaster_Little.brain.root.ain";
pub const BRAIN_NEW_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_FloormasterMini.brain.root.ain";
pub const WANDER_MOD: &str = "Floormaster.brain.wander.module";
const WANDER_VERB: u32 = 696_969_026;
const SYSTEM_RANGE: f32 = 25.0;
const DISCOVER_ANGLE: f32 = 180.0;
const DISCOVER_RANGE: f32 = 20.0;
const VERT_MIN: f32 = -15.0;
const VERT_MAX: f32 = 15.0;
const INTUITION_RANGE: f32 = 8.0;
const INTUITION_TRACK: f32 = 12.0;
pub const SEND: &str = "OneShotSendFloormasterLittleEnlargementMessage";
pub const FORCE: &str = "SelectorGenericForceResult";
pub const SUCCESS: &str = "ExecuteGenericSetResultSuccess";
pub const FORCED: &str = "ForcedResult";
pub const RESULT_SUCCESS: i32 = 2;
pub const MODULE_ROOT: u16 = 500;
pub const FILE_ROW: usize = 12;

pub fn own() -> [&'static str; 9] {
    [ACTOR_NEW, BSA_NEW, ROOT_NEW, ATTACK_NEW, MORPH_NEW, BRAIN_NEW, PERC_NEW, COMMON_NEW, GPT_NEW]
}

fn work(p: &str) -> String {
    match p.strip_suffix(".bgyml") {
        Some(s) => format!("Work/{s}.gyml"),
        None => format!("Work/{p}"),
    }
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| Error::Msg(format!("small hand: the pack has no {p}, the game files differ")))
}

pub fn stem(p: &str) -> &str {
    p.strip_prefix("AI/").and_then(|s| s.strip_suffix(".ainb")).unwrap_or(p)
}

pub fn file(p: &str) -> &str {
    p.strip_prefix("AI/").unwrap_or(p)
}

pub fn rename(a: &mut Ainb, i: usize, name: &str) {
    let o: u32 = a.pool.add(name);
    a.els[i][8..12].copy_from_slice(&o.to_le_bytes());
    a.els[i][12..16].copy_from_slice(&murmur3_32(name.as_bytes(), 0).to_le_bytes());
}

fn word(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn file_rows(a: &Ainb) -> usize {
    word(&a.modc, 0).unwrap_or(0) as usize
}

fn file_at(a: &Ainb, i: usize) -> Option<&str> {
    a.pool.get(word(&a.modc, 4 + FILE_ROW * i)?)
}

pub fn files(a: &Ainb) -> Vec<&str> {
    (0..file_rows(a)).filter_map(|i| file_at(a, i)).collect()
}

pub fn repoint(a: &mut Ainb, old: &str, new: &str) -> Res<()> {
    let at: Vec<usize> = (0..file_rows(a)).filter(|i| file_at(a, *i) == Some(old)).collect();
    if at.len() != 1 {
        return Err(Error::Msg(format!("small hand: the file table does not name {old} exactly once")));
    }
    let o: u32 = a.pool.add(new);
    let p: usize = 4 + FILE_ROW * at[0];
    a.modc[p..p + 4].copy_from_slice(&o.to_le_bytes());
    Ok(())
}

fn reaches(a: &Ainb, from: usize, name: &str, seen: &mut Vec<usize>) -> bool {
    if seen.contains(&from) {
        return false;
    }
    seen.push(from);
    if a.el_type(from) == 0 && a.el_name(from) == name {
        return true;
    }
    let kids: Vec<usize> = a.params[from].plugs.iter().map(|p| p.a as usize).collect();
    kids.into_iter().any(|k| k < a.els.len() && reaches(a, k, name, seen))
}

fn checked(a: &Ainb) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("small hand: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(Error::Format("small hand: the written graph does not read back"));
    }
    Ok(out)
}

pub fn no_merge(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let ok: Vec<usize> = a.find_els(SUCCESS);
    let Some(done) = ok.first().copied() else {
        return Err(Error::Format("small hand: the graph has no node that just succeeds"));
    };
    let mut cut: Vec<usize> = Vec::new();
    for i in a.find_els(FORCE) {
        let first: Option<usize> = a.params[i].plugs.first().map(|p| p.a as usize);
        let Some(k) = first.filter(|k| *k < a.els.len() && a.params[i].plugs.len() == 1) else {
            continue;
        };
        if a.el_type(k) == MODULE_ROOT && reaches(&a, k, SEND, &mut Vec::new()) {
            cut.push(i);
        }
    }
    if cut.len() != 1 {
        return Err(Error::Format("small hand: the graph does not have exactly one merge step to cut"));
    }
    a.params[cut[0]].plugs[0].a = done as u32;
    a.set_prop_s32(cut[0], FORCED, RESULT_SUCCESS)?;
    checked(&a)
}

pub fn root(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    for (old, new) in [(ATTACK, ATTACK_NEW), (MORPH, MORPH_NEW)] {
        let at: Vec<usize> = a.find_els(stem(old));
        if at.len() != 1 {
            return Err(Error::Msg(format!("small hand: the action list does not name {} exactly once", stem(old))));
        }
        rename(&mut a, at[0], stem(new));
        repoint(&mut a, file(old), file(new))?;
    }
    retitle(&mut a, stem(ROOT_NEW));
    checked(&a)
}

pub fn titled(raw: &[u8], path: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    retitle(&mut a, stem(path));
    checked(&a)
}

pub fn brain(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let wanders: Vec<usize> = a.find_els(WANDER_MOD);
    if wanders.is_empty() {
        return Err(Error::Format("small hand: brain root lacks Floormaster.brain.wander.module"));
    }
    for i in wanders {
        a.set_prop_bool(i, "IsCheckTargetBySystem", true)?;
    }
    retitle(&mut a, stem(BRAIN_NEW));
    checked(&a)
}

pub fn perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    y.root.set("DefaultFilter", Node::Str("PerceptionFilterEnemy".to_string()));
    y.root.set("UseSight", Node::Bool(true));
    y.root.set("UseIntuition", Node::Bool(true));
    y.root.set("IsForceSystemRange", Node::Bool(true));
    y.root.set("ForceSystemRange", Node::F32(SYSTEM_RANGE));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(Error::Format("small hand: perception lacks SightParam"))?;
    sight.set("DiscoverAngle", Node::F32(DISCOVER_ANGLE));
    sight.set("DiscoverHorizontalRange", Node::F32(DISCOVER_RANGE));
    sight.set("DiscoverVerticalCloseRangeMin", Node::F32(VERT_MIN));
    sight.set("DiscoverVerticalCloseRangeMax", Node::F32(VERT_MAX));
    sight.set("DiscoverVerticalRangeMin", Node::F32(VERT_MIN));
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(Error::Format("small hand: perception lacks IntuitionParam"))?;
    intui.set("Range", Node::F32(INTUITION_RANGE));
    intui.set("TrackRange", Node::F32(INTUITION_TRACK));
    y.write()
}

pub fn common(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    y.root.set("IsEnableOutRoomHomePos", Node::Bool(true));
    y.root.set("IsReturnToHomePosition", Node::Bool(false));
    y.root.set("SelectIdleBrainVerbDefault", Node::U32(WANDER_VERB));
    y.write()
}

pub fn gpt(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let comps: &mut Node = y.root.get_mut("Components").ok_or(Error::Format("small hand: GameParameterTable has no Components"))?;
    let want: String = format!("?{COMMON}");
    if comps.get("EnemyCommonParam").and_then(Node::as_str) != Some(want.as_str()) {
        return Err(Error::Msg(format!("small hand: GameParameterTable EnemyCommonParam does not match {want}")));
    }
    comps.set("EnemyCommonParam", Node::Str(format!("?{COMMON_NEW}")));
    y.write()
}

pub fn bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if y.root.get(MAIN_KEY).and_then(|v| v.as_str()) != Some(MAIN_OLD) {
        return Err(Error::Format("small hand: the BSA parameters do not name the hand's action list, the game files differ"));
    }
    if y.root.get(BRAIN_KEY).and_then(|v| v.as_str()) != Some(BRAIN_OLD) {
        return Err(Error::Format("small hand: the BSA parameters do not name the hand's brain root, the game files differ"));
    }
    y.root.set(MAIN_KEY, Node::Str(MAIN_NEW.to_string()));
    y.root.set(BRAIN_KEY, Node::Str(BRAIN_NEW_AIN.to_string()));
    y.write()
}

pub fn actor_param(base: &[u8]) -> Res<Vec<u8>> {
    let y: Byml = Byml::parse(base)?;
    let comps: Option<&Node> = y.root.get("Components");
    for (k, v) in [("BSARef", BSA), ("PerceptionReceiverRef", PERC), ("GameParameterTableRef", GPT)] {
        let want: String = format!("?{v}");
        if comps.and_then(|c| c.get(k)).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(Error::Msg(format!("small hand: the actor does not name {want} for {k}, the game files differ")));
        }
    }
    let inner: Node = Node::Map(vec![
        ("BSARef".to_string(), Node::Str(format!("?{BSA_NEW}"))),
        ("GameParameterTableRef".to_string(), Node::Str(format!("?{GPT_NEW}"))),
        ("PerceptionReceiverRef".to_string(), Node::Str(format!("?{PERC_NEW}"))),
    ]);
    let out: Byml = Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(work(ACTOR))), ("Components".to_string(), inner)]), version: 7, big: false };
    out.write()
}

pub fn build(base: &[Entry]) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(CLASS) || e.name.contains("_Solo")) {
        return Err(Error::Msg(format!("small hand: the {BASE} pack already holds files named {CLASS}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    out.push(Entry { name: ACTOR_NEW.to_string(), data: actor_param(&get(base, ACTOR)?.data)? });
    out.push(Entry { name: BSA_NEW.to_string(), data: bsa(&get(base, BSA)?.data)? });
    out.push(Entry { name: ROOT_NEW.to_string(), data: root(&get(base, ROOT)?.data)? });
    out.push(Entry { name: ATTACK_NEW.to_string(), data: titled(&no_merge(&get(base, ATTACK)?.data)?, ATTACK_NEW)? });
    out.push(Entry { name: MORPH_NEW.to_string(), data: titled(&no_merge(&get(base, MORPH)?.data)?, MORPH_NEW)? });
    out.push(Entry { name: BRAIN_NEW.to_string(), data: brain(&get(base, BRAIN)?.data)? });
    out.push(Entry { name: PERC_NEW.to_string(), data: perc(&get(base, PERC)?.data)? });
    out.push(Entry { name: COMMON_NEW.to_string(), data: common(&get(base, COMMON)?.data)? });
    out.push(Entry { name: GPT_NEW.to_string(), data: gpt(&get(base, GPT)?.data)? });
    Ok(out)
}

pub fn rows_for(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize) -> Res<usize> {
    let mut a: Node = rows::need(info, BASE, ACTOR_INFO)?.clone();
    let h: i32 = heap(rows::own_heap(info, BASE)?, base_len, len)?;
    let v: Node = match a.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(h.max(0) as u32),
        _ => Node::I32(h),
    };
    a.set(HEAP, v);
    a.set(ROW_ID, Node::Str(CLASS.to_string()));
    let mut g: Node = rows::need(game, BASE, GAME_ACTOR_INFO)?.clone();
    g.set(ROW_ID, Node::Str(CLASS.to_string()));
    if rows::find(info, CLASS).is_some() || rows::find(game, CLASS).is_some() {
        return Err(Error::Msg(format!("small hand: the actor tables already hold {CLASS}")));
    }
    let i: usize = rows::insert(info, a)?;
    let j: usize = rows::insert(game, g)?;
    if i != j {
        return Err(Error::Msg(format!("small hand: {CLASS} sits at {i} in the actor table and at {j} in the game actor table")));
    }
    Ok(i)
}

pub fn tags(t: &mut Table) -> Res<()> {
    let own: Vec<String> = t.tags_of(BASE);
    if own.is_empty() {
        return Err(Error::Msg(format!("small hand: {BASE} has no tag row, the game files differ")));
    }
    if t.find(CLASS).is_some() {
        return Err(Error::Msg(format!("small hand: the tag table already holds {CLASS}")));
    }
    t.insert(CLASS, &own)?;
    Ok(())
}

pub fn pack_of() -> String {
    format!("Pack/Actor/{CLASS}.pack.zs")
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pack::placed_of(rf, outs, &[CLASS])
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = Made::default();
    let path: String = format!("Pack/Actor/{BASE}.pack.zs");
    if rf.has(&pack_of())? {
        return Err(Error::Msg(format!("small hand: the game already ships {CLASS}")));
    }
    let bz: Vec<u8> = match have(&path) {
        Some(z) => z,
        None => rf.read(&path)?,
    };
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let es: Vec<Entry> = build(&base)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    for p in own() {
        let len: usize = get(&es, p)?.data.len();
        let own_size: u32 = file_size(rst, &near, p, len)?;
        let sz: u32 = if p == ACTOR_NEW {
            let parent: u32 = rst.get(ACTOR).ok_or(Error::Format("small hand: the hand's actor file has no size table entry"))?;
            own_size + parent
        } else if p == GPT_NEW {
            let floor: u32 = rst.get(GPT).map_or(0, |n| n.saturating_add(rsizetable::align(len as u64) as u32));
            own_size.max(floor)
        } else {
            own_size
        };
        m.sizes.push((p.to_string(), sz));
    }
    m.sizes.push((pack_of(), pack_size(raw.len())?));
    m.outs.push(Out { path: pack_of(), z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
    let (iraw, iid): (Vec<u8>, u32) = current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    rows_for(&mut info, &mut game, braw.len(), raw.len())?;
    tags(&mut tag)?;
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    let root: PB = pk.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(Error::Format("small hand: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t)?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::title;

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn base(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&format!("Pack/Actor/{BASE}.pack.zs")).unwrap()).unwrap()
    }

    fn reads(a: &Ainb) -> bool {
        !a.find_els(SEND).is_empty()
    }

    fn live(a: &Ainb) -> bool {
        let r: usize = crate::ainb::root(a).unwrap();
        reaches(a, r, SEND, &mut Vec::new())
    }

    #[test]
    fn the_names_stay_apart_and_the_stem_drops_the_folder_and_extension() {
        assert_eq!(stem(ATTACK), "Floormaster_Little.action.basicattack.module");
        assert_eq!(stem(MORPH_NEW), "FloormasterMini.action.metamorphose.module");
        assert_eq!(own().len(), 9);
        assert!(own().iter().all(|p| p.contains("FloormasterMini")));
        assert!(CLASS.starts_with("Enemy_C_"));
        assert_eq!(pack_of(), "Pack/Actor/Enemy_C_FloormasterMini.pack.zs");
        assert_eq!(work(ACTOR), "Work/Actor/Enemy_Floormaster_Little.engine__actor__ActorParam.gyml");
    }

    #[test]
    fn the_merge_step_is_live_in_the_vanilla_graphs_and_gone_from_the_clone() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        for n in [ATTACK, MORPH] {
            let old: Ainb = Ainb::parse(&get(&es, n).unwrap().data).unwrap();
            assert!(reads(&old) && live(&old), "{n}");
            let new: Ainb = Ainb::parse(&no_merge(&get(&es, n).unwrap().data).unwrap()).unwrap();
            assert!(!live(&new), "{n}");
            assert_eq!(new.els.len(), old.els.len(), "{n}");
            assert!(audit(&new).is_empty(), "{n}");
        }
    }

    #[test]
    fn the_cut_selector_reports_success_not_busy() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        for n in [ATTACK, MORPH] {
            let old: Ainb = Ainb::parse(&get(&es, n).unwrap().data).unwrap();
            let new: Ainb = Ainb::parse(&no_merge(&get(&es, n).unwrap().data).unwrap()).unwrap();
            let cut: Vec<usize> = (0..old.els.len()).filter(|&i| old.params[i].plugs.first().map(|p| p.a) != new.params[i].plugs.first().map(|p| p.a)).collect();
            assert_eq!(cut.len(), 1, "{n}");
            assert_eq!(old.prop_s32(cut[0], FORCED), Some(1), "{n}");
            assert_eq!(new.prop_s32(cut[0], FORCED), Some(RESULT_SUCCESS), "{n}");
        }
    }

    #[test]
    fn a_graph_without_a_merge_step_is_refused() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        assert!(no_merge(&get(&es, ROOT).unwrap().data).is_err());
        let once: Vec<u8> = no_merge(&get(&es, MORPH).unwrap().data).unwrap();
        assert!(no_merge(&once).is_err());
    }

    #[test]
    fn element_hashes_follow_their_names_so_a_renamed_module_matches_its_file() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        let a: Ainb = Ainb::parse(&get(&es, ROOT).unwrap().data).unwrap();
        for i in 0..a.els.len() {
            if a.el_type(i) == 0 {
                assert_eq!(a.el_hash(i), murmur3_32(a.el_name(i).as_bytes(), 0), "{}", a.el_name(i));
            }
        }
        let n: Ainb = Ainb::parse(&root(&get(&es, ROOT).unwrap().data).unwrap()).unwrap();
        assert_eq!(n.find_els(stem(ATTACK_NEW)).len(), 1);
        assert_eq!(n.find_els(stem(MORPH_NEW)).len(), 1);
        assert!(n.find_els(stem(ATTACK)).is_empty() && n.find_els(stem(MORPH)).is_empty());
        assert_eq!(n.els.len(), a.els.len());
    }

    #[test]
    fn the_clone_pack_adds_five_files_and_leaves_every_vanilla_file_alone() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        let out: Vec<Entry> = build(&es).unwrap();
        assert_eq!(out.len(), es.len() + own().len());
        let back: Vec<Entry> = sarc::parse(&sarc::write(&out).unwrap()).unwrap();
        for e in &es {
            assert_eq!(sarc::get(&back, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
        let a: Byml = Byml::parse(&get(&back, ACTOR_NEW).unwrap().data).unwrap();
        assert_eq!(a.root.get("$parent").and_then(|v| v.as_str()), Some(work(ACTOR).as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("BSARef")).and_then(|v| v.as_str()), Some(format!("?{BSA_NEW}").as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("PerceptionReceiverRef")).and_then(|v| v.as_str()), Some(format!("?{PERC_NEW}").as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get("GameParameterTableRef")).and_then(|v| v.as_str()), Some(format!("?{GPT_NEW}").as_str()));
        let b: Byml = Byml::parse(&get(&back, BSA_NEW).unwrap().data).unwrap();
        assert_eq!(b.root.get(MAIN_KEY).and_then(|v| v.as_str()), Some(MAIN_NEW));
        assert_eq!(b.root.get(BRAIN_KEY).and_then(|v| v.as_str()), Some(BRAIN_NEW_AIN));
        let v: Byml = Byml::parse(&get(&back, BSA).unwrap().data).unwrap();
        assert_eq!(v.root.get(MAIN_KEY).and_then(|v| v.as_str()), Some(MAIN_OLD));
        assert_eq!(v.root.get(BRAIN_KEY).and_then(|v| v.as_str()), Some(BRAIN_OLD));
        let br: Ainb = Ainb::parse(&get(&back, BRAIN_NEW).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        for i in br.find_els(WANDER_MOD) {
            assert_eq!(br.prop_bool(i, "IsCheckTargetBySystem"), Some(true));
        }
        let pr: Byml = Byml::parse(&get(&back, PERC_NEW).unwrap().data).unwrap();
        assert_eq!(pr.root.get("DefaultFilter"), Some(&Node::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(pr.root.get("UseSight"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("ForceSystemRange"), Some(&Node::F32(SYSTEM_RANGE)));
        let si: &Node = pr.root.get("SightParam").unwrap();
        assert_eq!(si.get("DiscoverAngle"), Some(&Node::F32(DISCOVER_ANGLE)));
        assert_eq!(si.get("DiscoverHorizontalRange"), Some(&Node::F32(DISCOVER_RANGE)));
        assert_eq!(si.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(VERT_MIN)));
        assert_eq!(si.get("DiscoverVerticalCloseRangeMax"), Some(&Node::F32(VERT_MAX)));
        assert_eq!(si.get("DiscoverVerticalRangeMin"), Some(&Node::F32(VERT_MIN)));
        let it: &Node = pr.root.get("IntuitionParam").unwrap();
        assert_eq!(it.get("Range"), Some(&Node::F32(INTUITION_RANGE)));
        assert_eq!(it.get("TrackRange"), Some(&Node::F32(INTUITION_TRACK)));
        let cm: Byml = Byml::parse(&get(&back, COMMON_NEW).unwrap().data).unwrap();
        assert_eq!(cm.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        assert_eq!(cm.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(cm.root.get("SelectIdleBrainVerbDefault"), Some(&Node::U32(WANDER_VERB)));
        let gp: Byml = Byml::parse(&get(&back, GPT_NEW).unwrap().data).unwrap();
        assert_eq!(gp.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str), Some(format!("?{COMMON_NEW}").as_str()));
        assert!(build(&out).is_err());
    }

    #[test]
    fn the_staged_clone_has_a_pack_rows_tags_and_sizes_and_the_vanilla_pack_is_not_written() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let paths: Vec<&str> = m.outs.iter().map(|o| o.path.as_str()).collect();
        assert!(paths.contains(&pack_of().as_str()) && paths.contains(&ACTOR_INFO) && paths.contains(&GAME_ACTOR_INFO) && paths.contains(&TAG));
        assert!(!paths.contains(&format!("Pack/Actor/{BASE}.pack.zs").as_str()));
        for p in own() {
            assert!(m.sizes.iter().any(|s| s.0 == p && s.1 > 0), "{p}");
        }
        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        assert!(rows::find(&info, CLASS).is_some() && rows::find(&game, CLASS).is_some() && rows::find(&info, BASE).is_some());
        let tg: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        assert_eq!(tg.tags_of(CLASS), tg.tags_of(BASE));
        let again: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(m.outs.iter().zip(again.outs.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
    }

    fn agree(es: &[Entry], path: &str) {
        let a: Ainb = Ainb::parse(&get(es, path).unwrap().data).unwrap();
        assert_eq!(title(&a), Some(stem(path)), "{path} header");
        let mut listed: Vec<String> = (0..a.els.len()).map(|i| a.el_name(i)).filter(|n| n.ends_with(".module")).map(|n| format!("{n}.ainb")).collect();
        listed.sort();
        listed.dedup();
        let mut table: Vec<String> = files(&a).into_iter().map(str::to_string).collect();
        table.sort();
        assert_eq!(table, listed, "{path}: the file table and the module elements");
        for f in table {
            let Some(e) = es.iter().find(|e| e.name == format!("AI/{f}")) else { continue };
            assert_eq!(title(&Ainb::parse(&e.data).unwrap()), f.strip_suffix(".ainb"), "{path} names {f}");
        }
    }

    #[test]
    fn list_names_file_table_and_file_headers_agree_in_the_game_hand_and_the_clone() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let es: Vec<Entry> = base(&mut rf);
        for p in [ROOT, ATTACK, MORPH] {
            agree(&es, p);
        }
        let out: Vec<Entry> = build(&es).unwrap();
        for p in [ROOT_NEW, ATTACK_NEW, MORPH_NEW, BRAIN_NEW] {
            agree(&out, p);
        }
        let a: Ainb = Ainb::parse(&get(&out, ROOT_NEW).unwrap().data).unwrap();
        let rows: Vec<&str> = files(&a);
        let was: Ainb = Ainb::parse(&get(&es, ROOT).unwrap().data).unwrap();
        assert_eq!(rows.len(), files(&was).len());
        let moved: Vec<(&str, &str)> = files(&was).into_iter().zip(rows.iter().copied()).filter(|(x, y)| x != y).collect();
        assert_eq!(moved, vec![(file(ATTACK), file(ATTACK_NEW)), (file(MORPH), file(MORPH_NEW))]);
    }

    #[test]
    fn a_build_with_encounters_on_ships_the_clone_the_pot_table_names() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::difficulty::MORE, crate::settings::Value::Int(200)).unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "small hand build", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/hand_mods").join(std::process::id().to_string());
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-hand", crate::modpack::Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let at = |p: &str| -> PB { p.split('/').fold(b.root.join("romfs"), |a, s| a.join(s)) };
        let pot: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fs::read(at("Pack/Actor/Obj_Pot_A_01.pack.zs")).unwrap()).unwrap()).unwrap();
        let table: String = format!("Drop/DropSubTable/{}.game__drop__DropSubTable.bgyml", crate::difficulty::surprises::POT.own);
        let rows: String = format!("{:?}", Byml::parse(&get(&pot, &table).unwrap().data).unwrap().root);
        assert!(rows.contains(&format!("{CLASS}.engine__actor__ActorParam.gyml")), "the pot table names the clone");
        assert!(at(&pack_of()).is_file(), "the build writes {}", pack_of());
        let clone: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fs::read(at(&pack_of())).unwrap()).unwrap()).unwrap();
        for p in own() {
            assert!(clone.iter().any(|e| e.name == p), "{p}");
        }
        for p in [ROOT_NEW, ATTACK_NEW, MORPH_NEW] {
            agree(&clone, p);
        }
    }

    fn built(rf: &mut Romfs, outs: &[Out], p: &str) -> Vec<Entry> {
        let z: Vec<u8> = outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).unwrap_or_else(|| rf.read(p).unwrap());
        sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap()
    }

    fn clone_over(rf: &mut Romfs, o: &crate::difficulty::Opts) -> (Vec<Out>, Made) {
        let outs: Vec<Out> = crate::difficulty::stage(rf, o, &none, "seed").unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()) };
        let t: Rst = rsizetable::load(rf).unwrap();
        let m: Made = stage(rf, &have, &t).unwrap();
        (outs, m)
    }

    #[test]
    fn more_enemies_leaves_the_game_hand_and_floormaster_files_byte_identical() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { extra: 200, encounters: true, ..crate::difficulty::Opts::default() };
        let (outs, m): (Vec<Out>, Made) = clone_over(&mut rf, &o);
        let hand: String = format!("Pack/Actor/{BASE}.pack.zs");
        for p in [hand.as_str(), "Pack/Actor/Enemy_Floormaster.pack.zs"] {
            assert!(!outs.iter().chain(m.outs.iter()).any(|x| x.path == p), "{p} is not written");
        }
        let was: Vec<Entry> = base(&mut rf);
        let clone: Vec<Entry> = built(&mut rf, &m.outs, &pack_of());
        assert_eq!(clone.len(), was.len() + own().len());
        for e in &was {
            assert_eq!(sarc::get(&clone, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
        let drops: Vec<Entry> = built(&mut rf, &outs, "Pack/Actor/Obj_Pot_A_01.pack.zs");
        let table: String = format!("Drop/DropSubTable/{}.game__drop__DropSubTable.bgyml", crate::difficulty::surprises::POT.own);
        let rows: String = format!("{:?}", Byml::parse(&get(&drops, &table).unwrap().data).unwrap().root);
        assert!(rows.contains(&format!("{CLASS}.engine__actor__ActorParam.gyml")) && !rows.contains(&format!("{BASE}.engine__actor__ActorParam.gyml")));
    }

    #[test]
    fn the_clone_is_cut_from_the_staged_hand_and_keeps_its_one_hit_grab() {
        use crate::difficulty::hurt;
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { extra: 200, encounters: true, hurt: hurt::Hurt::OneHit, ..crate::difficulty::Opts::default() };
        let (outs, m): (Vec<Out>, Made) = clone_over(&mut rf, &o);
        let grab: String = format!("{}{BASE}{}", hurt::GRAB_DIR, hurt::GRAB_EXT);
        let value = |es: &[Entry]| -> Option<Node> { Byml::parse(&get(es, &grab).unwrap().data).unwrap().root.get(hurt::GRAB_KEY).cloned() };
        let hand: Vec<Entry> = built(&mut rf, &outs, &format!("Pack/Actor/{BASE}.pack.zs"));
        let clone: Vec<Entry> = built(&mut rf, &m.outs, &pack_of());
        assert_eq!(value(&hand), Some(Node::I32(hurt::KILL_INT)));
        assert_eq!(value(&clone), value(&hand));
        assert_ne!(value(&base(&mut rf)), value(&hand), "the game's own grab is not the one hit value");
        for e in &hand {
            assert_eq!(sarc::get(&clone, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
    }

    #[test]
    fn the_clone_actor_entry_covers_the_actor_it_is_a_child_of() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let size = |p: &str| -> u32 { m.sizes.iter().find(|s| s.0 == p).unwrap().1 };
        assert!(size(ACTOR_NEW) >= t.get(ACTOR).unwrap(), "{} against {}", size(ACTOR_NEW), t.get(ACTOR).unwrap());
    }
}
