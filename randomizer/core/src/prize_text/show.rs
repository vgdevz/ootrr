use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fmt::Write as W;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::bfevfl::{Bf, Flow, Kind};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::flow_locations::{dict_id, edit_bytes, path_of, Req};
use crate::modpack::{Host, Pack};
use crate::murmur::murmur3_32;
use crate::pickup_pack::closure::{actor_file, chain, dangling_with, select, Chain, Pool, COMPONENTS};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, sizes, Layers, Spec, PACK_DICT};
use crate::placement::hash_of;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Built;
use crate::staging::{BANC_DICT, MARGIN};
use crate::zs;
use crate::TITLE_ID;

use super::dig::{reveal, show, Show, HEART};
use super::plan;

pub const TALON: &str = "LLR Talons Chickens";
pub const POTION: &str = crate::flow_extra::potion::BOTTLE;
pub const MILK: &str = "Item_OrnamentalBottle_Milk";
pub const BOTTLE: &str = "Weapon_Bottle";
pub const WON: &str = "IsClear_Minigame_FindOutCucco";
const TALON_FLOW: &str = "Minigame_FindOutCucco.bfevfl";
const TALON_LOOK: (usize, &str, &str) = (233, "Event340", "TurnTargetActorName");
const POTION_FLOW: &str = "Npc_Hylia_020_Shop_Child.bfevfl";
const TAKE: &str = "Event133";
const OFFSTAGE: &str = "EventGoOffstageForUser";
const DROPPED: &str = "AnimationResources";
const PERFORMER: &str = "EventPerformerRef";
const MEMBER: &str = "EventMemberRef";
const PERFORMER_FROM: &str = "Item_Ocarina_Fairy";
const SEED: &str = "ootrr prize show";
const SONG: &str = "Item_Melody_";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub loc: &'static str,
    pub name: &'static str,
    pub map: &'static str,
    pub hash: u64,
    pub old: &'static str,
    pub top: f32,
    pub yaw: f32,
    pub until: Option<&'static str>,
    pub acts: bool,
}

pub const SPOTS: [Spot; 2] = [
    Spot {
        loc: TALON,
        name: "Obj_TalonPrize",
        map: "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs",
        hash: 11457557478267217151,
        old: MILK,
        top: 151.7,
        yaw: -1.189_243_4,
        until: Some(WON),
        acts: false,
    },
    Spot {
        loc: POTION,
        name: "Obj_PotionShopPrize",
        map: "Banc/Market/Market_Child_Dynamic.bcett.byml.zs",
        hash: 6177505292770218128,
        old: BOTTLE,
        top: 101.08,
        yaw: -std::f32::consts::FRAC_PI_2,
        until: None,
        acts: true,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub model: String,
    pub item: String,
}

fn built(content: &str, s: &Spec, l: &Layers) -> Look {
    Look { model: l.model.clone().unwrap_or_else(|| s.item.clone()), item: content.to_string() }
}

pub fn look(d: &Data, item: &str, fixed: Option<&str>) -> Option<Look> {
    if crate::ap::item::foreign_actor(d, item).is_some() {
        return None;
    }
    match show(d, item, fixed) {
        Show::Heart => Some(Look { model: HEART.to_string(), item: HEART.to_string() }),
        Show::Shipped(a) => Some(Look { model: a.to_string(), item: a.to_string() }),
        Show::Built(p) => p.spec().ok().map(|(s, l)| built(&p.content, &s, &l)),
        Show::Nothing(_) => {
            let a: String = d.item(item)?.actor.clone()?;
            let t: &crate::shops::Table = crate::shops::table().ok()?;
            Some(Look { model: crate::shops::jobs::donor(t, &a).unwrap_or_else(|| a.clone()), item: a })
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub spot: Spot,
    pub item: String,
    pub look: Look,
}

pub fn plan_displays(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> (Vec<Shown>, Vec<String>) {
    let mut out: Vec<Shown> = Vec::new();
    let mut left: Vec<String> = Vec::new();
    for s in SPOTS {
        let Some(item) = plan::actual(seed, s.loc) else {
            continue;
        };
        if d.vanilla_of(s.loc) == Some(item) {
            continue;
        }
        match look(d, item, fixed.get(s.loc).map(String::as_str)) {
            Some(l) => out.push(Shown { spot: s, item: item.to_string(), look: l }),
            None => left.push(format!("{} ({item}): no model to show", s.loc)),
        }
    }
    (out, left)
}

#[derive(Clone, Debug)]
pub struct Made {
    pub name: String,
    pub look: String,
    pub pack: Vec<u8>,
    pub fresh: (String, usize),
    pub peers: Vec<(String, usize)>,
    pub project: Option<String>,
}

fn s(x: &str) -> Node {
    Node::Str(x.to_string())
}

fn load(rf: &mut Romfs, base: Option<&PB>, name: &str) -> Res<Vec<Entry>> {
    sarc::parse(&start(rf, base, &pack_of(name))?)
}

pub fn make(rf: &mut Romfs, base: Option<&PB>, spot: &Spot, look: &Look) -> Res<Made> {
    if rf.has(&pack_of(spot.name))? {
        return Err(E::Msg(format!("the game already ships {}", spot.name)));
    }
    let mut names: Vec<&str> = vec![MILK, look.model.as_str()];
    if spot.acts {
        names.push(PERFORMER_FROM);
    }
    if look.item.starts_with(SONG) {
        names.push(look.item.as_str());
    }
    let mut p: Pool = Pool::default();
    for n in names {
        p.add_pack(&load(rf, base, n)?)?;
    }
    let peers: Vec<(String, usize)> = p.files.iter().map(|e| (e.0.clone(), e.1.len())).collect();
    let lk: Chain = chain(&p, &look.model)?;
    let tint: Option<(String, String)> = crate::shelf::actor::tinted_harp(&p, &look.item, &look.model);
    let plain_ref: &str = lk.comps.get("ModelInfoRef").map(String::as_str).ok_or_else(|| E::Msg(format!("{} has no model to show", look.model)))?;
    let model: &str = tint.as_ref().map_or(plain_ref, |t| t.0.as_str());
    let tpl: Byml = p.byml(&actor_file(MILK))?;
    let mut root: Node = tpl.root.clone();
    let comps: &mut Node = root.get_mut(COMPONENTS).ok_or_else(|| E::Msg(format!("{MILK} has no components, the game files differ")))?;
    if !comps.set("ModelInfoRef", s(model)) {
        return Err(E::Msg(format!("{MILK} has no model reference, the game files differ")));
    }
    if let Some(n) = lk.comps.get("ActorNameRef") {
        comps.set("ActorNameRef", s(n));
    }
    if spot.acts {
        let c: Chain = chain(&p, PERFORMER_FROM)?;
        let r: &String = c.comps.get(PERFORMER).ok_or_else(|| E::Msg(format!("{PERFORMER_FROM} takes no part in events, the game files differ")))?;
        comps.set(PERFORMER, s(r));
        comps.remove(MEMBER);
    }
    let a: Vec<u8> = Byml { root, version: tpl.version, big: false }.write()?;
    let fresh: (String, usize) = (actor_file(spot.name), a.len());
    p.add(&fresh.0, &a)?;
    let files: Vec<String> = select(&p, spot.name)?;
    let c: Chain = chain(&p, spot.name)?;
    let known: BS<String> = p.files.keys().cloned().collect();
    if let Some(f) = dangling_with(&p, &files, &known, &c)?.first() {
        return Err(E::Msg(format!("{f} is referenced by the prize display {} but left out", spot.name)));
    }
    let es: Vec<Entry> = files
        .iter()
        .map(|f| p.get(f).map(|x| Entry { name: f.clone(), data: x.to_vec() }).ok_or_else(|| E::Msg(format!("the prize display {} has no data for {f}", spot.name))))
        .collect::<Res<Vec<Entry>>>()?;
    Ok(Made { name: spot.name.to_string(), look: look.model.clone(), pack: sarc::write(&es)?, fresh, peers, project: tint.map(|t| t.1) })
}

pub fn add_rows(info: &mut Byml, game: &mut Byml, m: &Made) -> Res<()> {
    let heap: i32 = rows::own_heap(info, MILK)?.max(rows::own_heap(info, &m.look)?).max(rows::own_heap(info, PERFORMER_FROM)?).checked_add(rows::HEAP_MARGIN).ok_or(E::Format("prize display: the heap size does not fit"))?;
    let mut a: Node = rows::actor_row(rows::need(info, &m.look, ACTOR_INFO)?, &m.name, (heap + 7) / 8 * 8);
    a.remove(DROPPED);
    if let Some(x) = &m.project {
        a.set("ModelProjectName", s(x));
    }
    let g: Node = rows::game_row(rows::need(game, MILK, GAME_ACTOR_INFO)?, rows::need(game, &m.look, GAME_ACTOR_INFO)?, &m.name);
    let i: usize = rows::insert(info, a)?;
    let j: usize = rows::insert(game, g)?;
    if i != j {
        return Err(E::Msg(format!("the display row {} sits at {i} in the actor table and at {j} in the game actor table", m.name)));
    }
    Ok(())
}

pub fn fresh_hash(raw: &[u8], key: &str) -> u64 {
    let b: &[u8] = key.as_bytes();
    let mut h: u64 = (u64::from(murmur3_32(b, 1)) << 32) | u64::from(murmur3_32(b, 2));
    while h == 0 || raw.windows(8).any(|w| w == h.to_le_bytes()) {
        h = h.wrapping_add(1);
    }
    h
}

fn f32s(v: &[f32]) -> Node {
    Node::Arr(v.iter().map(|x| Node::F32(*x)).collect())
}

fn when(flag: &str, not: bool) -> Node {
    Node::Map(vec![("FlagName".to_string(), s(flag)), ("IsCheckLazy".to_string(), Node::Bool(false)), ("IsNegation".to_string(), Node::Bool(not))])
}

fn bottom(info: &Byml, look: &str) -> Res<f32> {
    let y: Option<f32> = match rows::need(info, look, ACTOR_INFO)?.get("ModelAabbMin").and_then(|m| m.get("Y")) {
        Some(Node::F32(v)) => Some(*v),
        Some(Node::F64(v)) => Some(*v as f32),
        Some(Node::I32(v)) => Some(*v as f32),
        _ => None,
    };
    y.ok_or_else(|| E::Msg(format!("{look} has no model size in the actor table")))
}

pub fn edit_map(raw: &[u8], x: &Shown, low: f32) -> Res<Vec<u8>> {
    let sp: &Spot = &x.spot;
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or_else(|| E::Msg(format!("{} has no actor list", sp.map)))?;
    let a: &mut Node = list.iter_mut().find(|a| hash_of(a) == Some(sp.hash)).ok_or_else(|| E::Msg(format!("{} has no actor {}, the game files differ", sp.map, sp.hash)))?;
    if a.get("Gyaml").and_then(|v| v.as_str()) != Some(sp.old) {
        return Err(E::Msg(format!("actor {} in {} is not {}, the game files differ", sp.hash, sp.map, sp.old)));
    }
    let mut after: Node = a.clone();
    let at: &mut Vec<Node> = a.get_mut("Translate").and_then(|t| t.as_arr_mut()).ok_or(E::Format("prize display: the vanilla display has no position"))?;
    let Some(h) = at.get_mut(1) else {
        return Err(E::Format("prize display: the vanilla display's position is cut short"));
    };
    *h = Node::F32(sp.top - low);
    a.set("Gyaml", s(sp.name));
    a.set("Rotate", f32s(&[0.0, sp.yaw, 0.0]));
    a.set("IsPhysicsStable", Node::Bool(true));
    if let Some(flag) = sp.until {
        a.set("Presence", when(flag, true));
        let h: u64 = fresh_hash(raw, &format!("{SEED} {}", sp.loc));
        after.remove("Name");
        after.set("Hash", Node::U64(h));
        after.set("Phive", Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))]));
        after.set("SRTHash", Node::U32(murmur3_32(&h.to_le_bytes(), 0)));
        after.set("Presence", when(flag, false));
        list.push(after);
    }
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(E::Msg(format!("prize display: {} does not read back", sp.map)));
    }
    Ok(out)
}

pub fn talon_req(old: &str, new: &str) -> Req {
    Req { index: TALON_LOOK.0, event: TALON_LOOK.1.to_string(), param: TALON_LOOK.2.to_string(), old: old.to_string(), new: new.to_string() }
}

fn takes(f: &Flow) -> Option<usize> {
    let hits: Vec<usize> = f.events.iter().filter(|e| e.name == TAKE).filter_map(|e| match &e.kind {
        Kind::Action { actor, act, .. } => {
            let a: &crate::bfevfl::Actor = f.actors.get(*actor as usize)?;
            a.actions.get(*act as usize).is_some_and(|x| x == OFFSTAGE).then_some(*actor as usize)
        }
        _ => None,
    }).collect();
    match hits.as_slice() {
        [i] => Some(*i),
        _ => None,
    }
}

pub fn retake(raw: &[u8], name: &str) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let mut n: usize = 0;
    for f in &mut b.flows {
        if let Some(i) = takes(f).filter(|i| f.actors[*i].name == BOTTLE) {
            f.actors[i].name = name.to_string();
            n += 1;
        }
    }
    if n != 1 {
        return Err(E::Msg(format!("prize display: {n} scenes take the bottle off the potion shop's counter instead of 1")));
    }
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Done {
    pub root: PB,
    pub files: usize,
    pub report: String,
}

struct File {
    path: String,
    raw: Vec<u8>,
    old: usize,
}

fn read(rf: &mut Romfs, base: Option<&PB>, modded: bool, path: &str, edit: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<File> {
    let first: Vec<u8> = start(rf, base, path)?;
    let raw: Vec<u8> = edit(&first)?;
    let old: usize = if modded { first.len() } else { rf.read_zs(path)?.len() };
    Ok(File { path: path.to_string(), raw, old })
}

fn dict(rf: &Romfs, path: &str) -> Res<Option<u32>> {
    let id: Option<u32> = dict_id(&rf.read(path)?);
    Ok(if path.starts_with("Banc/") { Some(id.unwrap_or(BANC_DICT)) } else { id })
}

pub fn run(romfs: &P, base: Option<&P>, load: &P, mod_name: &str, host: Host, shown: &[Shown]) -> Res<Done> {
    let b: Option<PB> = base.map(|x| x.to_path_buf()).filter(|x| x.is_dir());
    let mut rf: Romfs = Romfs::open(romfs)?;
    let (mut rst, modded): (Rst, bool) = match b.as_ref().map(|x| x.join(TABLE_PATH)).filter(|p| p.is_file()) {
        Some(p) => (Rst::parse(&rf.zs.decompress(&fs::read(p)?)?)?, true),
        None => (rsizetable::load(&mut rf)?, false),
    };
    let mut made: Vec<Made> = Vec::new();
    for x in shown {
        made.push(make(&mut rf, b.as_ref(), &x.spot, &x.look).map_err(|e| E::Msg(format!("the prize display for {} cannot be built: {e}", x.item)))?);
    }
    let firsts: Vec<Vec<u8>> = [ACTOR_INFO, GAME_ACTOR_INFO].iter().map(|t| start(&mut rf, b.as_ref(), t)).collect::<Res<Vec<Vec<u8>>>>()?;
    let (mut info, mut game): (Byml, Byml) = (Byml::parse(&firsts[0])?, Byml::parse(&firsts[1])?);
    for m in &made {
        add_rows(&mut info, &mut game, m)?;
    }
    let mut files: Vec<File> = Vec::new();
    for (i, (t, y)) in [(ACTOR_INFO, &info), (GAME_ACTOR_INFO, &game)].into_iter().enumerate() {
        let old: usize = if modded { firsts[i].len() } else { rf.read_zs(t)?.len() };
        files.push(File { path: t.to_string(), raw: y.write()?, old });
    }
    for x in shown {
        let low: f32 = bottom(&info, &x.look.model)?;
        files.push(read(&mut rf, b.as_ref(), modded, x.spot.map, |r: &[u8]| edit_map(r, x, low))?);
        let file: File = if x.spot.acts {
            read(&mut rf, b.as_ref(), modded, &path_of(POTION_FLOW), |r: &[u8]| retake(r, x.spot.name))?
        } else {
            read(&mut rf, b.as_ref(), modded, &path_of(TALON_FLOW), |r: &[u8]| edit_bytes(r, &[talon_req(MILK, x.spot.name)]))?
        };
        files.push(file);
    }
    let pk: Pack = Pack::create_for(load, TITLE_ID, mod_name, host)?;
    let id: u32 = dict_id(&rf.read(&pack_of(MILK))?).unwrap_or(PACK_DICT);
    for m in &made {
        let path: String = pack_of(&m.name);
        rst.set_size(&path, sizes::pack_size(m.pack.len())?)?;
        let n: u32 = sizes::file_size(&rst, &m.peers, &m.fresh.0, m.fresh.1)?;
        rst.set_size(&m.fresh.0, n)?;
        pk.write_romfs(&path, &zs::compress_raw(&m.pack, Some(id))?)?;
    }
    for f in &files {
        pk.write_romfs(&f.path, &zs::compress_raw(&f.raw, dict(&rf, &f.path)?)?)?;
        if f.raw.len() > f.old {
            rst.grow(&f.path, f.old as u64, f.raw.len() as u64, MARGIN)?;
        }
    }
    pk.write_romfs(TABLE_PATH, &rst.to_zs()?)?;
    let mut note: String = String::new();
    for x in shown {
        let _ = writeln!(note, "  {} | {} | {} with the {} model", x.spot.loc, x.item, x.spot.name, x.look.model);
    }
    Ok(Done { root: pk.root, files: files.len() + made.len() + 1, report: note })
}

pub fn after(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, mut b: Built) -> Res<Built> {
    if !reveal(seed)? {
        return Ok(b);
    }
    let d: Data = crate::child_wallet::load(&seed.settings()?.settings)?;
    let order: crate::slice::tier_order::Verdict = crate::slice::tier_order::fixed_actors(&d, seed)?;
    let (shown, left): (Vec<Shown>, Vec<String>) = plan_displays(&d, seed, &order.assign);
    if !shown.is_empty() {
        let base: PB = b.root.join("romfs");
        let done: Done = run(romfs, Some(&base), load, mod_name, host, &shown)?;
        if done.root != b.root {
            return Err(E::Msg(format!("the prize displays went to {} and not to the seed mod {}", done.root.display(), b.root.display())));
        }
        b.counts.files += done.files;
        let _ = writeln!(b.report, "Prizes that stand on a counter as their real item, not tested in the game:");
        b.report.push_str(&done.report);
    }
    for l in left {
        let _ = writeln!(b.report, "  prize display skipped: {l}");
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{generate_data, GenOpts};

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn foreign_items_are_skipped_and_fixed_tier_is_respected() {
        let mut d: Data = Data::load().unwrap();
        let f: crate::ap::item::Foreign = crate::ap::item::Foreign { label: "Hammer (show test)".to_string(), item: "Hammer".to_string(), player: "show test".to_string(), progression: true };
        crate::ap::item::register(&mut d, &[f]).unwrap();
        assert_eq!(look(&d, "Hammer (show test)", None), None);
        assert_eq!(look(&d, "Progressive Hookshot", None).unwrap().model, "Item_Hookshot");
        assert_eq!(look(&d, "Progressive Hookshot", Some("Item_Longshot")).unwrap().model, "Item_Longshot");
    }

    #[test]
    fn counters_keep_vanilla_model_when_reveal_off_and_build_cleanly_when_reveal_on() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut st_on: Settings = Settings::default();
        st_on.set(crate::flow_extra::potion::SETTING, Value::Bool(true)).unwrap();
        st_on.set(crate::prize_text::SETTING, Value::Bool(true)).unwrap();
        st_on.set(crate::prize_text::REVEAL, Value::Bool(true)).unwrap();
        let mut st_off: Settings = st_on.clone();
        st_off.set(crate::prize_text::REVEAL, Value::Bool(false)).unwrap();
        let o: GenOpts = GenOpts {
            plando: vec![
                crate::slice::plando::parse(&format!("{TALON}=Lens of Truth")).unwrap(),
                crate::slice::plando::parse(&format!("{POTION}=Rupees (20)")).unwrap(),
            ],
            ..Default::default()
        };
        let sf_on: SeedFile = generate_data(&d, &st_on, "show test", &o).unwrap().seed_file;
        let mut sf_off: SeedFile = sf_on.clone();
        sf_off.settings_string = st_off.encode().unwrap();
        let dir_on: PB = std::env::temp_dir().join(format!("ootrr_show_on_{}", std::process::id()));
        let dir_off: PB = std::env::temp_dir().join(format!("ootrr_show_off_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir_on);
        let _ = fs::remove_dir_all(&dir_off);
        let b_on: Built = crate::slice::edit::build_for(&sf_on, &root, &dir_on, "show", Host::Longshot).unwrap();
        let b_off: Built = crate::slice::edit::build_for(&sf_off, &root, &dir_off, "show", Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let out_on: PB = b_on.root.join("romfs");
        let out_off: PB = b_off.root.join("romfs");
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &out_on).unwrap().is_none(), "flow-loads failed on prize_show build");
        for sp in SPOTS {
            assert!(out_on.join(pack_of(sp.name)).is_file(), "missing {}", sp.name);
            assert!(!out_off.join(pack_of(sp.name)).exists(), "unexpected {} when reveal off", sp.name);
        }
        let _ = fs::remove_dir_all(&dir_on);
        let _ = fs::remove_dir_all(&dir_off);
    }
}
