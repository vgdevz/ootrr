use super::pack::{self, work, Made};
use crate::custom_enemies::readback as rb;
use crate::ainb::{retitle, Ainb};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::murmur::murmur3_32;
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::tag::Table;
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;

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
pub const WANDER: &str = "AI/Floormaster.brain.wander.module.ainb";
pub const WANDER_NEW: &str = "AI/FloormasterMini.brain.wander.module.ainb";
pub const MIN_PERC: &str = "AI/Floormaster.MinimumPerceptionSetTarget.module.module.ainb";
pub const MIN_PERC_NEW: &str = "AI/FloormasterMini.MinimumPerceptionSetTarget.module.module.ainb";
pub const UTILITY: &str = "AI/Enemy_Floormaster_Little.utility.root.ainb";
pub const UTILITY_NEW: &str = "AI/Enemy_C_FloormasterMini.utility.root.ainb";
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
pub const UTIL_KEY: &str = "UtilityAinPath";
pub const UTIL_OLD: &str = "Work/AI/Root/Enemy/Enemy_Floormaster_Little.utility.root.ain";
pub const UTIL_NEW: &str = "Work/AI/Root/Enemy/Enemy_C_FloormasterMini.utility.root.ain";
pub const WANDER_MOD: &str = "Floormaster.brain.wander.module";
const LAND_BATTLE_MOD: &str = "Bokoblin.brain.landbattle.module";
const SWITCH_ROOM: &str = "EnemyCommon.brain.switchbraincheckdungeonroom.module";
const INSIDE_TERR: &str = "QueryPerceptionFilterConditionInsideTerritory";
const CHECK_TERR: &str = "EnemyCommon.SelectorCheckTerritory.module.module";
const INSIDE_PLUG: &str = "InsideTerritory";
const OUTSIDE_PLUG: &str = "IsOutOfTerritory";
const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
const LAND_VERB: i32 = 12;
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

pub fn own() -> [&'static str; 12] {
    [ACTOR_NEW, BSA_NEW, ROOT_NEW, ATTACK_NEW, MORPH_NEW, BRAIN_NEW, WANDER_NEW, MIN_PERC_NEW, UTILITY_NEW, PERC_NEW, COMMON_NEW, GPT_NEW]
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
    rb::sound(a, format_args!("small hand: "), "; ")?;
    rb::graph(a, rb::Keep::Ins, Error::Format("small hand: the written graph does not read back"))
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

pub fn min_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let terrs: Vec<usize> = a.find_els(INSIDE_TERR);
    if terrs.is_empty() {
        return Err(Error::Format("small hand: MinimumPerceptionSetTarget lacks QueryPerceptionFilterConditionInsideTerritory"));
    }
    for i in terrs {
        a.force_bool(i, "IsActive", false)?;
    }
    let checks: Vec<usize> = a.find_els(CHECK_TERR);
    if checks.is_empty() {
        return Err(Error::Format("small hand: MinimumPerceptionSetTarget lacks SelectorCheckTerritory"));
    }
    for i in checks {
        let base: usize = a.params[i].pl[2][1] as usize;
        let len: usize = a.params[i].pl[2][0] as usize;
        let inside: u32 = a.params[i].group(2).iter().find(|p| a.pool.get(p.b) == Some(INSIDE_PLUG)).map(|p| p.a).ok_or(Error::Format("small hand: SelectorCheckTerritory lacks InsideTerritory plug"))?;
        let mut wired: bool = false;
        for p in &mut a.params[i].plugs[base..base + len] {
            if a.pool.get(p.b) == Some(OUTSIDE_PLUG) {
                p.a = inside;
                wired = true;
            }
        }
        if !wired {
            return Err(Error::Format("small hand: SelectorCheckTerritory lacks IsOutOfTerritory plug"));
        }
    }
    retitle(&mut a, stem(MIN_PERC_NEW));
    checked(&a)
}

pub fn wander(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let rooms: Vec<usize> = a.find_els(SWITCH_ROOM);
    if rooms.is_empty() {
        return Err(Error::Format("small hand: wander module lacks switchbraincheckdungeonroom"));
    }
    for i in rooms {
        a.set_prop_bool(i, "IsSwitchOutside", false)?;
    }
    let mps: Vec<usize> = a.find_els(stem(MIN_PERC));
    if mps.is_empty() {
        return Err(Error::Format("small hand: wander module lacks MinimumPerceptionSetTarget"));
    }
    for i in mps {
        rename(&mut a, i, stem(MIN_PERC_NEW));
    }
    repoint(&mut a, file(MIN_PERC), file(MIN_PERC_NEW))?;
    retitle(&mut a, stem(WANDER_NEW));
    checked(&a)
}

pub fn utility(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchors: Vec<usize> = a.find_els(ANCHOR_HOME);
    if anchors.len() != 1 {
        return Err(Error::Format("small hand: utility root should have one ExecuteSetHomePosFromRoomAnchor"));
    }
    let anchor_el: usize = anchors[0];
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor_el)).map(|pos| (i, pos)))
        .ok_or(Error::Format("small hand: utility Simultaneous does not call ExecuteSetHomePosFromRoomAnchor"))?;
    a.params[sim_el].remove_plug(2, pos)?;
    retitle(&mut a, stem(UTILITY_NEW));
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
        rename(&mut a, i, stem(WANDER_NEW));
    }
    repoint(&mut a, file(WANDER), file(WANDER_NEW))?;
    let lands: Vec<usize> = a.find_els(LAND_BATTLE_MOD);
    if lands.is_empty() {
        return Err(Error::Format("small hand: brain root lacks Bokoblin.brain.landbattle.module"));
    }
    for i in lands {
        a.set_prop_s32(i, "TerritoryOutSideSetBrainVerb", LAND_VERB)?;
    }
    retitle(&mut a, stem(BRAIN_NEW));
    checked(&a)
}

pub fn perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    y.root.set("DefaultFilter", Node::Str("PerceptionFilterEnemy".to_string()));
    y.root.set("DisableIfInsideEnemyForbidArea", Node::Bool(false));
    y.root.set("NoReceiveEmitInEnemyForbidArea", Node::Bool(false));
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
    if y.root.get(UTIL_KEY).and_then(|v| v.as_str()) != Some(UTIL_OLD) {
        return Err(Error::Format("small hand: the BSA parameters do not name the hand's utility root, the game files differ"));
    }
    y.root.set(MAIN_KEY, Node::Str(MAIN_NEW.to_string()));
    y.root.set(BRAIN_KEY, Node::Str(BRAIN_NEW_AIN.to_string()));
    y.root.set(UTIL_KEY, Node::Str(UTIL_NEW.to_string()));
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
    out.push(Entry { name: WANDER_NEW.to_string(), data: wander(&get(base, WANDER)?.data)? });
    out.push(Entry { name: MIN_PERC_NEW.to_string(), data: min_perc(&get(base, MIN_PERC)?.data)? });
    out.push(Entry { name: UTILITY_NEW.to_string(), data: utility(&get(base, UTILITY)?.data)? });
    out.push(Entry { name: PERC_NEW.to_string(), data: perc(&get(base, PERC)?.data)? });
    out.push(Entry { name: COMMON_NEW.to_string(), data: common(&get(base, COMMON)?.data)? });
    out.push(Entry { name: GPT_NEW.to_string(), data: gpt(&get(base, GPT)?.data)? });
    Ok(out)
}

pub fn rows_for(info: &mut Byml, game: &mut Byml, base_len: usize, len: usize) -> Res<usize> {
    pack::rows_as("small hand", info, game, BASE, CLASS, base_len, len)
}

pub fn tags(t: &mut Table) -> Res<()> {
    pack::tags_as("small hand", t, BASE, CLASS)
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
    let bz: Vec<u8> = pack::read_z(rf, have, &path)?;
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
    pack::packed(&mut m, CLASS, &raw, pid)?;
    let mut t: pack::Tables = pack::Tables::load(rf, have)?;
    rows_for(&mut t.info, &mut t.game, braw.len(), raw.len())?;
    tags(&mut t.tag)?;
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    pack::write_staged(rf, pk, rst, "small hand: no size table", stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickup_pack::rows::ACTOR_INFO;
    use crate::pickup_pack::rows::GAME_ACTOR_INFO;
    use std::path::PathBuf as PB;
    use crate::pickup_pack::tag::TAG;
    use crate::ainb::audit;
    use crate::pickup_pack::rows;
    use std::fs;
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
        assert_eq!(own().len(), 12);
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
        assert_eq!(b.root.get(UTIL_KEY).and_then(|v| v.as_str()), Some(UTIL_NEW));
        let v: Byml = Byml::parse(&get(&back, BSA).unwrap().data).unwrap();
        assert_eq!(v.root.get(MAIN_KEY).and_then(|v| v.as_str()), Some(MAIN_OLD));
        assert_eq!(v.root.get(BRAIN_KEY).and_then(|v| v.as_str()), Some(BRAIN_OLD));
        assert_eq!(v.root.get(UTIL_KEY).and_then(|v| v.as_str()), Some(UTIL_OLD));
        let br: Ainb = Ainb::parse(&get(&back, BRAIN_NEW).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        for i in br.find_els(stem(WANDER_NEW)) {
            assert_eq!(br.prop_bool(i, "IsCheckTargetBySystem"), Some(true));
        }
        for i in br.find_els(LAND_BATTLE_MOD) {
            assert_eq!(br.prop_s32(i, "TerritoryOutSideSetBrainVerb"), Some(LAND_VERB));
        }
        let wd: Ainb = Ainb::parse(&get(&back, WANDER_NEW).unwrap().data).unwrap();
        assert!(audit(&wd).is_empty(), "{:?}", audit(&wd));
        for i in wd.find_els(SWITCH_ROOM) {
            assert_eq!(wd.prop_bool(i, "IsSwitchOutside"), Some(false));
        }
        let mp: Ainb = Ainb::parse(&get(&back, MIN_PERC_NEW).unwrap().data).unwrap();
        assert!(audit(&mp).is_empty(), "{:?}", audit(&mp));
        for i in mp.find_els(INSIDE_TERR) {
            let g: usize = mp.find_in(i, 1, "IsActive").unwrap();
            assert_eq!(mp.input(1, g).unwrap().val, &[0, 0, 0, 0]);
        }
        let checks: Vec<usize> = mp.find_els(CHECK_TERR);
        assert_eq!(checks.len(), 2);
        for i in checks {
            let inside: u32 = mp.params[i].group(2).iter().find(|p| mp.pool.get(p.b) == Some(INSIDE_PLUG)).unwrap().a;
            let outside: u32 = mp.params[i].group(2).iter().find(|p| mp.pool.get(p.b) == Some(OUTSIDE_PLUG)).unwrap().a;
            assert_eq!(outside, inside);
        }
        let ut: Ainb = Ainb::parse(&get(&back, UTILITY_NEW).unwrap().data).unwrap();
        assert!(audit(&ut).is_empty(), "{:?}", audit(&ut));
        let anchor_el: usize = ut.find_els(ANCHOR_HOME)[0];
        assert!(!(0..ut.els.len()).filter(|&i| ut.el_type(i) == 3).any(|i| ut.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anchor_el))));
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
        for p in [ROOT_NEW, ATTACK_NEW, MORPH_NEW, BRAIN_NEW, WANDER_NEW, MIN_PERC_NEW, UTILITY_NEW] {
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
