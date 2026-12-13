use std::collections::BTreeMap as BMap;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node as N};
use crate::difficulty::ambush::{actor, floats, fresh, link, vec3};
use crate::difficulty::gates::{id_for, AREA, AREA_NODE, BOOL, CREATE, DELETE, GRAPH, HIT_NODE, INT, NAME, POINTER, RESPAWN, STR};
use crate::difficulty::ground::{self, Ground};
use crate::difficulty::horde;
use crate::enemy_rando::plan::Pick;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::murmur::murmur3_32;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const CEILING: &str = "Enemy_Wallmaster";
pub const HANGING: &str = "Enemy_Skulltula";
pub const FALLING: &str = "FallingCeiling";
pub const CEILING_REACH: f32 = 11.0;
pub const SEED: &str = "ootrr enemy wallmaster";
pub const PREFIX: &str = "Gimmick_Wallmaster_";
pub const NODE: &str = "ActorLogicWallmaster";
pub const AND_NODE: &str = "OperateAND";
pub const LAYER: &str = "Player,Enemy";
pub const ACTIVE: &str = "IsActive";
pub const FIRST: &str = "IsNotPlayFirstPerformance";
pub const SIZE: [f32; 3] = [3.201_176, 2.478_366_6, 10.289_129];
pub const MARGIN: f32 = 10.0;
pub const DROP: f32 = 3.12;
pub const LISTS: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const DYNAMIC: &str = "_Dynamic.bcett";
pub const STATIC: &str = "_Static.bcett";

#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    pub wall: String,
    pub area: String,
    pub module: String,
    pub graph: String,
}

pub fn names(map: &str, hash: u64) -> Names {
    let key: String = format!("{SEED} {map} {hash:x}");
    let wall: String = id_for(CEILING, &format!("{key} wallmaster"), &[]);
    let area: String = id_for(AREA, &format!("{key} area"), &[]);
    let tag: u32 = murmur3_32(format!("{key} module").as_bytes(), 0);
    let name: String = format!("{PREFIX}{tag:08x}");
    Names { wall, area, module: format!("Logic/Module/{PREFIX}{tag:08x}/{name}.logic.module.ain"), graph: format!("Logic/{name}.logic.module.ainb") }
}

pub fn covers(arrivals: &[[f32; 3]], p: [f32; 3]) -> bool {
    arrivals.iter().any(|a| (a[0] - p[0]).abs() <= SIZE[0] + MARGIN && (a[2] - p[2]).abs() <= SIZE[2] + MARGIN && a[1] <= p[1] + SIZE[1] + MARGIN && a[1] >= p[1] - CEILING_REACH - SIZE[1] - MARGIN)
}

pub fn under(w: &N, floor: Option<f32>) -> Res<[f32; 3]> {
    let p: [f32; 3] = vec3(w, "Translate").ok_or(E::Format("enemy randomizer: a Wallmaster has no position"))?;
    Ok([p[0], floor.unwrap_or(p[1] - DROP), p[2]])
}

fn lst<'a>(y: &'a mut Byml, k: &str) -> Res<&'a mut Vec<N>> {
    y.root.get_mut(k).and_then(|a| a.as_arr_mut()).ok_or_else(|| E::Msg(format!("enemy randomizer: the map has no {k} list, the game files differ")))
}

fn pair(a: u64, b: u64) -> N {
    N::Arr(vec![N::U64(a.min(b)), N::U64(a.max(b))])
}

pub fn add(y: &mut Byml, raws: &[&[u8]], taken: &mut Vec<u64>, map: &str, w: &N, floor: Option<f32>) -> Res<Names> {
    let h: u64 = hash_of(w).ok_or(E::Format("enemy randomizer: a Wallmaster has no hash"))?;
    let n: Names = names(map, h);
    let at: [f32; 3] = under(w, floor)?;
    let mut area: u64 = fresh(raws, &format!("{SEED} {map} {h:x} area hash"));
    while taken.contains(&area) {
        area = area.wrapping_add(1);
    }
    taken.push(area);
    let mut group: u64 = fresh(raws, &format!("{SEED} {map} {h:x} group hash"));
    while taken.contains(&group) {
        group = group.wrapping_add(1);
    }
    taken.push(group);
    let acts: &mut Vec<N> = lst(y, "Actors")?;
    if acts.iter().any(|a| hash_of(a) == Some(h)) {
        return Err(E::Msg(format!("enemy randomizer: the Wallmaster {h:x} is already in the static map of {map}")));
    }
    let mut a: N = actor("Area", area, at, [0.0; 3]);
    a.set("Scale", floats(SIZE));
    acts.push(w.clone());
    acts.push(a);
    let mut g: N = N::Map(Vec::new());
    g.set("Hash", N::U64(group));
    g.set("Logic", N::Str(n.module.clone()));
    g.set("References", N::Arr(vec![link(&n.wall, h), link(&n.area, area)]));
    let gs: &mut Vec<N> = lst(y, "AiGroups")?;
    let i: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > group)).unwrap_or(gs.len());
    gs.insert(i, g);
    for k in LISTS {
        if y.root.get(k).is_some() {
            lst(y, k)?.push(pair(h, area));
        }
    }
    Ok(n)
}

pub fn build(a: &mut Ainb, n: &Names) -> Res<usize> {
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let area_name: Vec<u8> = a.pool.add(&n.area).to_le_bytes().to_vec();
    let wall_name: Vec<u8> = a.pool.add(&n.wall).to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();
    let layer: Vec<u8> = a.pool.add(LAYER).to_le_bytes().to_vec();
    for id in [&n.wall, &n.area] {
        if (0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(id.as_str())) {
            return Err(E::Msg(format!("enemy randomizer: the Wallmaster graph already has a node named {id}")));
        }
    }
    let seed_a: String = format!("{SEED} {} node", n.area);
    let seed_h: String = format!("{SEED} {} hit", n.area);
    let seed_i: String = format!("{SEED} {} inside", n.area);
    let seed_w: String = format!("{SEED} {} node", n.wall);
    let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
        .prop(STR, "AddLayer", empty)
        .prop(STR, NAME, area_name)
        .prop(STR, "Layer", layer)
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero.clone())
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .out_ptr("SensorHitInfo", POINTER);
    area.role = QUERY;
    let area_at: usize = a.add_node(&area)?;
    let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
        .prop(BOOL, "NoEventPause", zero.clone())
        .idle(INT, "ActorNum", one.clone())
        .idle(BOOL, "IsRecordContactActorLink", zero.clone())
        .idle(BOOL, "SendMessage", zero.clone())
        .constant(STR, "ActorName", player)
        .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
        .out(BOOL, "IsHit")
        .spare(BOOL, "IsNotHit")
        .spare_ptr("ContactActorLinkPtr", POINTER);
    hit.role = QUERY;
    let hit_at: usize = a.add_node(&hit)?;
    let mut inside: Spec = Spec::node(AND_NODE, &seed_i).linked(BOOL, "BoolMulti", hit_at, 0).idle(BOOL, "UpdateOnce", zero.clone()).spare(BOOL, "False").out(BOOL, "True");
    inside.role = QUERY;
    let inside_at: usize = a.add_node(&inside)?;
    let mut wall: Spec = Spec::node(NODE, &seed_w)
        .prop(STR, NAME, wall_name)
        .linked(BOOL, ACTIVE, inside_at, 1)
        .idle(BOOL, FIRST, zero.clone())
        .idle(BOOL, CREATE, one)
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero)
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive");
    wall.role = QUERY;
    a.add_node(&wall)?;
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("the Wallmaster graph no longer checks out: {}", bad.join(", "))));
    }
    Ok(4)
}

pub fn graph(raw: &[u8], n: &Names) -> Res<Out> {
    let mut a: Ainb = Ainb::parse(raw)?;
    build(&mut a, n)?;
    let g: Vec<u8> = a.write()?;
    Ok(Out { path: n.graph.clone(), old: 0, new: g.len(), z: g })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrote {
    pub file: String,
    pub pick: Pick,
}

pub fn is_fix(p: &Pick) -> bool {
    p.to == CEILING
}

pub fn static_of(file: &str) -> String {
    file.replace(DYNAMIC, STATIC)
}

struct Held {
    y: Byml,
    raw: Vec<u8>,
    dict: u32,
    at: Option<usize>,
}

fn held(rf: &mut Romfs, have: Have, outs: &[Out], path: &str) -> Res<Held> {
    if let Some(i) = outs.iter().position(|o| o.path == path) {
        let raw: Vec<u8> = rf.zs.decompress(&outs[i].z)?;
        return Ok(Held { y: Byml::parse(&raw)?, raw, dict: dict_id(&outs[i].z).unwrap_or(BANC_DICT), at: Some(i) });
    }
    let (raw, dict): (Vec<u8>, Option<u32>) = crate::difficulty::extras::raw(rf, have, path)?;
    Ok(Held { y: Byml::parse(&raw)?, raw, dict: dict.unwrap_or(BANC_DICT), at: None })
}

fn keep(outs: &mut Vec<Out>, path: &str, h: Held) -> Res<()> {
    let bytes: Vec<u8> = h.y.write()?;
    let z: Vec<u8> = zs::compress_raw(&bytes, Some(h.dict))?;
    match h.at {
        Some(i) => {
            outs[i].new = bytes.len();
            outs[i].z = z;
        }
        None => outs.push(Out { path: path.to_string(), old: h.raw.len(), new: bytes.len(), z }),
    }
    Ok(())
}

fn source(rf: &Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

pub fn record(made: &mut Vec<Names>, n: Names) -> Res<()> {
    if made.iter().any(|m| m.graph == n.graph || m.module == n.module) {
        return Err(E::Msg(format!("enemy randomizer: two Wallmasters would share the module {}", n.graph)));
    }
    made.push(n);
    Ok(())
}

pub fn fix(rf: &mut Romfs, have: Have, all: Vec<(Out, Vec<Wrote>)>) -> Res<Vec<Out>> {
    let mut jobs: BMap<String, Vec<&Wrote>> = BMap::new();
    for s in all.iter().flat_map(|x| x.1.iter()).filter(|s| is_fix(&s.pick)) {
        let m: String = horde::map_of(&s.file).ok_or_else(|| E::Msg(format!("enemy randomizer: {}: the map of {} is not known, so the Wallmaster's area cannot be placed", s.pick.id, s.file)))?;
        jobs.entry(m).or_default().push(s);
    }
    let mut outs: Vec<Out> = all.iter().map(|x| x.0.clone()).collect();
    let mut made: Vec<Names> = Vec::new();
    for (map, list) in &jobs {
        let floor: Option<Ground> = ground::load(rf, map)?;
        let mut files: BMap<String, Held> = BMap::new();
        let mut taken: Vec<u64> = Vec::new();
        for s in list {
            let (from, to): (String, String) = (s.file.clone(), static_of(&s.file));
            for p in [&from, &to] {
                if !files.contains_key(p) {
                    let h: Held = held(rf, have, &outs, p)?;
                    files.insert(p.clone(), h);
                }
            }
            let node: N = if from == to {
                files.get(&from).and_then(|h| h.y.root.get("Actors")).and_then(|a| a.as_arr()).and_then(|a| a.iter().find(|x| hash_of(x) == Some(s.pick.hash))).cloned().ok_or(E::Format("enemy randomizer: a swapped Wallmaster is not in its map file"))?
            } else {
                let acts: &mut Vec<N> = files.get_mut(&from).map(|h| lst(&mut h.y, "Actors")).ok_or(E::Format("enemy randomizer: the map file is missing"))??;
                let i: usize = acts.iter().position(|x| hash_of(x) == Some(s.pick.hash)).ok_or(E::Format("enemy randomizer: a swapped Wallmaster is not in its map file"))?;
                acts.remove(i)
            };
            let w: Vec<f32> = vec3(&node, "Translate").map(|p| p.to_vec()).unwrap_or_default();
            let low: Option<f32> = match (&floor, w.as_slice()) {
                (Some(g), [x, y, z]) => g.floor_near(*x, *y, *z, 0.0, CEILING_REACH).map(|f| f.0),
                _ => None,
            };
            let mut put: Held = files.remove(&to).ok_or(E::Format("enemy randomizer: the static map is missing"))?;
            if from == to {
                lst(&mut put.y, "Actors")?.retain(|x| hash_of(x) != Some(s.pick.hash));
            }
            let mut raws: Vec<&[u8]> = files.values().map(|h| h.raw.as_slice()).collect();
            raws.push(&put.raw);
            let n: Names = add(&mut put.y, &raws, &mut taken, map, &node, low)?;
            files.insert(to, put);
            record(&mut made, n)?;
        }
        for (p, h) in files {
            keep(&mut outs, &p, h)?;
        }
    }
    if made.is_empty() {
        return Ok(outs);
    }
    let raw: Vec<u8> = source(rf, have, GRAPH)?;
    for n in &made {
        outs.push(graph(&raw, n)?);
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show as dump_of;
    use crate::ainb::Input;
    use crate::difficulty::extras::{files, gyaml, EXT};
    use crate::difficulty::horde as hz;
    use crate::difficulty::extras::pos as pos_of;
    use crate::enemy_rando::swap_mix::Mix;
    use crate::enemy_rando::swap_plando::{parse, Entry};
    use crate::enemy_rando::{data as ed, plan, write as ew};
    use std::collections::{BTreeMap as Tree, HashMap as Map};

    const VANILLA: &str = "Logic/BottomOfTheWell_Level_Room_01_Prefab_5bbb.logic.module.ainb";

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn num(n: &N) -> Option<u64> {
        match n {
            N::U64(v) => Some(*v),
            _ => None,
        }
    }

    fn map() -> Byml {
        let mut root: N = N::Map(Vec::new());
        root.set("Actors", N::Arr(vec![actor("Enemy_Keese", 7, [1.0, 2.0, 3.0], [0.0; 3])]));
        let mut g: N = N::Map(Vec::new());
        g.set("Hash", N::U64(u64::MAX));
        root.set("AiGroups", N::Arr(vec![g]));
        root.set("FarDeleteGroups", N::Arr(Vec::new()));
        root.set("SimultaneousGroups", N::Arr(Vec::new()));
        Byml { root, version: 7, big: false }
    }

    fn wallmaster(h: u64) -> N {
        let mut w: N = actor(CEILING, h, [10.0, 103.0, -4.0], [0.0; 3]);
        w.set("Dynamic", N::Map(vec![("DefaultDungeonRoomIndex".to_string(), N::I32(2))]));
        w
    }

    fn acts(y: &Byml) -> &[N] {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
    }

    #[test]
    fn the_names_are_fixed_by_the_map_and_the_hash_and_differ_between_wallmasters() {
        let a: Names = names("BottomOfTheWell", 0x47f5_97e7_045b_f703);
        assert_eq!(a, names("BottomOfTheWell", 0x47f5_97e7_045b_f703));
        let b: Names = names("BottomOfTheWell", 0x47f5_97e7_045b_f704);
        assert!(a.wall.starts_with("Enemy_Wallmaster_") && a.area.starts_with("Area_"));
        assert!(a.module != b.module && a.graph != b.graph);
        assert!(a.module.ends_with(".logic.module.ain") && a.graph.ends_with(".logic.module.ainb"));
        assert!(a.graph.trim_end_matches('b').ends_with(a.module.rsplit('/').next().unwrap_or("")));
    }

    #[test]
    fn a_wallmaster_gets_an_area_under_it_a_group_that_names_both_and_the_pairs_in_both_lists() {
        let mut y: Byml = map();
        let mut taken: Vec<u64> = Vec::new();
        let n: Names = add(&mut y, &[], &mut taken, "Test", &wallmaster(9), Some(100.5)).unwrap();
        let list: &[N] = acts(&y);
        assert_eq!(list.len(), 3);
        let wm: &N = list.iter().find(|a| hash_of(a) == Some(9)).unwrap();
        assert_eq!(gyaml(wm), CEILING);
        let area: &N = list.iter().find(|a| gyaml(a) == "Area").unwrap();
        assert_eq!(vec3(area, "Translate"), Some([10.0, 100.5, -4.0]));
        assert_eq!(vec3(area, "Scale"), Some(SIZE));
        let gs: &[N] = y.root.get("AiGroups").and_then(|a| a.as_arr()).unwrap();
        assert_eq!(gs.len(), 2);
        assert!(hash_of(&gs[0]).is_some_and(|g| g < u64::MAX));
        assert_eq!(gs[0].get("Logic").and_then(|l| l.as_str()), Some(n.module.as_str()));
        let refs: Vec<(&str, u64)> = gs[0].get("References").and_then(|r| r.as_arr()).unwrap().iter().map(|r| (r.get("Id").and_then(|i| i.as_str()).unwrap(), r.get("Reference").and_then(num).unwrap())).collect();
        assert_eq!(refs, vec![(n.wall.as_str(), 9), (n.area.as_str(), hash_of(area).unwrap())]);
        for k in LISTS {
            let l: &[N] = y.root.get(k).and_then(|a| a.as_arr()).unwrap();
            assert_eq!(l.len(), 1);
            let want: N = pair(9, hash_of(area).unwrap());
            assert_eq!(l[0], want);
        }
        let mut z: Byml = map();
        let bare: [f32; 3] = under(&wallmaster(9), None).unwrap();
        add(&mut z, &[], &mut taken, "Test", &wallmaster(9), None).unwrap();
        let a2: &N = acts(&z).iter().find(|a| gyaml(a) == "Area").unwrap();
        assert_eq!(vec3(a2, "Translate"), Some(bare));
        assert_eq!(bare, [10.0, 103.0 - DROP, -4.0]);
    }

    #[test]
    fn a_wallmaster_already_in_the_static_map_is_refused() {
        let mut y: Byml = map();
        let mut taken: Vec<u64> = Vec::new();
        add(&mut y, &[], &mut taken, "Test", &wallmaster(9), None).unwrap();
        assert!(add(&mut y, &[], &mut taken, "Test", &wallmaster(9), None).is_err());
    }

    #[test]
    fn nothing_is_touched_when_no_hanging_skulltula_became_a_wallmaster() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let out: Out = Out { path: "Banc/X/X_Dynamic.bcett.byml.zs".to_string(), z: vec![1, 2, 3], old: 3, new: 3 };
        let other: Wrote = Wrote { file: out.path.clone(), pick: Pick { id: "1".to_string(), map: "X".to_string(), hash: 1, from: "Enemy_Keese".to_string(), to: "Enemy_Poe".to_string() } };
        let outs: Vec<Out> = fix(&mut rf, &none, vec![(out.clone(), vec![other])]).unwrap();
        assert_eq!(outs.len(), 1);
        assert_eq!((outs[0].path.as_str(), outs[0].z.as_slice()), (out.path.as_str(), out.z.as_slice()));
    }

    fn lines(a: &Ainb, from: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut on: bool = false;
        for l in dump_of(a).lines() {
            if l.starts_with("element ") {
                let n: usize = l.split(' ').nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
                on = n >= from;
                if on {
                    out.push(l.split(' ').skip(2).collect::<Vec<&str>>().join(" "));
                }
            } else if on && !l.trim_start().starts_with("plug") {
                let cut: &str = l.split(" from ").next().unwrap_or(l);
                let cut: &str = cut.split(" flags ").next().unwrap_or(cut);
                out.push(if cut.contains("InstanceName") { "  prop str InstanceName".to_string() } else { cut.to_string() });
            }
        }
        out
    }

    fn block(v: &[String], name: &str) -> Vec<String> {
        let at: usize = v.iter().position(|l| l.ends_with(name) && l.starts_with("type 0 ")).unwrap();
        let mut out: Vec<String> = vec![v[at].clone()];
        out.extend(v[at + 1..].iter().take_while(|l| !l.starts_with("type ")).cloned());
        out
    }

    #[test]
    fn the_four_nodes_have_the_fields_and_flags_of_the_vanilla_module_and_are_wired_the_same_way() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let van: Ainb = Ainb::parse(&rf.read(VANILLA).unwrap()).unwrap();
        let mut mine: Ainb = Ainb::parse(&rf.read(GRAPH).unwrap()).unwrap();
        let first: usize = mine.els.len();
        let n: Names = names("BottomOfTheWell", 5);
        assert_eq!(build(&mut mine, &n).unwrap(), 4);
        let (v, m): (Vec<String>, Vec<String>) = (lines(&van, 0), lines(&mine, first));
        for k in [NODE, AREA_NODE, HIT_NODE, AND_NODE] {
            let b: Vec<String> = block(&m, k);
            assert!(v.windows(b.len()).any(|w| w == b.as_slice()), "{k} differs from the vanilla node:\n{b:#?}");
        }
        let at = |name: &str, nth: usize| -> usize { (0..van.els.len()).filter(|&i| van.el_name(i) == name).nth(nth).unwrap() };
        let ours = |name: &str| -> usize { (first..mine.els.len()).find(|&i| mine.el_name(i) == name).unwrap() };
        for (name, nth) in [(NODE, 0), (AREA_NODE, 1), (HIT_NODE, 0), (AND_NODE, 0)] {
            assert_eq!(mine.role(ours(name)), van.role(at(name, nth)), "{name}");
        }
        let wall: usize = ours(NODE);
        assert_eq!(mine.prop_str(wall, NAME), Some(n.wall.as_str()));
        let act: Input = mine.input(1, mine.find_in(wall, 1, ACTIVE).unwrap()).unwrap();
        assert_eq!(mine.el_name(act.src as usize), AND_NODE);
        assert_eq!(act.plug, 1);
        let and: usize = act.src as usize;
        let bm: Input = mine.input(1, mine.find_in(and, 1, "BoolMulti").unwrap()).unwrap();
        assert_eq!(mine.el_name(bm.src as usize), HIT_NODE);
        let hit: usize = bm.src as usize;
        let who: &str = mine.in_str(hit, "ActorName").unwrap();
        assert_eq!(who, "Player");
        let sens: Input = mine.input(5, mine.find_in(hit, 5, "SensorHitInfoMulti").unwrap()).unwrap();
        assert_eq!(mine.el_name(sens.src as usize), AREA_NODE);
        assert_eq!(mine.prop_str(sens.src as usize, NAME), Some(n.area.as_str()));
        assert_eq!(mine.prop_str(sens.src as usize, "Layer"), Some(LAYER));
        assert!(build(&mut mine, &n).is_err());
    }

    fn problems(rf: &mut Romfs, y: &Byml, built: Option<&Map<String, Vec<u8>>>, own: &[u64], ground: Option<&Ground>) -> (usize, Vec<String>) {
        let mut bad: Vec<String> = Vec::new();
        let mut seen: usize = 0;
        let by: Map<u64, &N> = acts(y).iter().filter_map(|a| hash_of(a).map(|h| (h, a))).collect();
        let groups: &[N] = y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&[]);
        for w in acts(y).iter().filter(|a| gyaml(a) == CEILING) {
            seen += 1;
            let h: u64 = hash_of(w).unwrap();
            let mine: Vec<&N> = groups.iter().filter(|g| g.get("References").and_then(|r| r.as_arr()).is_some_and(|r| r.iter().any(|x| x.get("Reference").and_then(num) == Some(h)))).collect();
            let [g] = mine.as_slice() else {
                bad.push(format!("{h:x}: member of {} groups", mine.len()));
                continue;
            };
            let refs: &[N] = g.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]);
            let id: &str = refs.iter().find(|x| x.get("Reference").and_then(num) == Some(h)).and_then(|x| x.get("Id")).and_then(|i| i.as_str()).unwrap_or("");
            let stem: &str = g.get("Logic").and_then(|l| l.as_str()).and_then(|l| l.rsplit('/').next()).unwrap_or("");
            let path: String = format!("Logic/{stem}b");
            let raw: Option<Vec<u8>> = built.and_then(|b| b.get(&path).cloned()).or_else(|| rf.read(&path).ok());
            let Some(Ok(a)) = raw.map(|r| Ainb::parse(&r)) else {
                bad.push(format!("{h:x}: the module {path} is not there"));
                continue;
            };
            let mut a: Ainb = a;
            let mut at: Option<usize> = (0..a.els.len()).find(|&i| a.el_name(i) == NODE && a.prop_str(i, NAME) == Some(id));
            if at.is_none() {
                let calls: Vec<String> = (0..a.els.len()).filter_map(|i| a.el_name(i).strip_suffix(".logic.module").map(|s| format!("Logic/{s}.logic.module.ainb"))).collect();
                for c in calls {
                    let Some(Ok(sub)) = rf.read(&c).ok().map(|r| Ainb::parse(&r)) else {
                        continue;
                    };
                    if let Some(i) = (0..sub.els.len()).find(|&i| sub.el_name(i) == NODE) {
                        eprintln!("wallmaster {h:x} {id} is driven by the called module {c}");
                        a = sub;
                        at = Some(i);
                        break;
                    }
                }
            }
            let Some(el) = at else {
                bad.push(format!("{h:x}: {path} has no {NODE} named {id}"));
                continue;
            };
            let linked: bool = a.find_in(el, 1, ACTIVE).and_then(|g| a.input(1, g)).is_some_and(|x| x.src >= 0);
            if !linked {
                bad.push(format!("{h:x}: {id} has no linked {ACTIVE}"));
            }
            if !own.contains(&h) {
                continue;
            }
            let area: Option<&N> = refs.iter().filter_map(|x| x.get("Reference").and_then(num)).filter_map(|r| by.get(&r).copied()).find(|a| gyaml(a) == "Area");
            let (Some(area), Some(p)) = (area, vec3(w, "Translate")) else {
                bad.push(format!("{h:x}: no Area in its group"));
                continue;
            };
            let floor: f32 = ground.and_then(|g| g.floor_near(p[0], p[1], p[2], 0.0, CEILING_REACH)).map(|f| f.0).unwrap_or(p[1] - DROP);
            let (c, s): ([f32; 3], [f32; 3]) = (vec3(area, "Translate").unwrap_or([f32::NAN; 3]), vec3(area, "Scale").unwrap_or([0.0; 3]));
            let inside: bool = (p[0] - c[0]).abs() <= s[0] && (floor - c[1]).abs() <= s[1] && (p[2] - c[2]).abs() <= s[2];
            if !inside || (floor - c[1]).abs() > 0.001 {
                bad.push(format!("{h:x}: the point under it {:?} is not inside the Area at {c:?} sized {s:?}", [p[0], floor, p[2]]));
            }
            let sets: Vec<&N> = ["FarDeleteGroups", "SimultaneousGroups"].iter().filter_map(|k| y.root.get(k)).collect();
            let ah: u64 = hash_of(area).unwrap_or(0);
            let want: N = pair(h, ah);
            if sets.iter().any(|l| !l.as_arr().is_some_and(|l| l.contains(&want))) {
                bad.push(format!("{h:x}: the pair with its Area is missing from a group list"));
            }
        }
        (seen, bad)
    }

    #[test]
    fn the_eleven_vanilla_wallmasters_pass_the_structural_check() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (mut seen, mut bad): (usize, Vec<String>) = (0, Vec::new());
        for f in files(&rf).unwrap().into_iter().filter(|f| f.ends_with(EXT) && f.contains(STATIC)) {
            let y: Byml = rf.read_byml(&f).unwrap();
            let (n, b): (usize, Vec<String>) = problems(&mut rf, &y, None, &[], None);
            seen += n;
            bad.extend(b.into_iter().map(|m| format!("{f}: {m}")));
        }
        eprintln!("vanilla Wallmasters checked: {seen}");
        assert_eq!(seen, 11);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn graphs(outs: &[Out]) -> Map<String, Vec<u8>> {
        outs.iter().filter(|o| o.path.ends_with(".ainb")).map(|o| (o.path.clone(), o.z.clone())).collect()
    }

    const CASES: usize = 4;

    fn drawn(rf: &mut Romfs, clear: bool) -> Vec<Vec<Pick>> {
        let d: &ed::Data = ed::data().unwrap();
        let s: ew::Scan = ew::scan(rf, &none, &[HANGING]).unwrap();
        let mut arr: Map<String, Vec<[f32; 3]>> = Map::new();
        let k: &ed::Kind = d.kind(CEILING).unwrap();
        let forced: Vec<Entry> = d
            .placements
            .iter()
            .filter(|p| p.scope == ed::Scope::Enemy && p.source == ed::Source::Vanilla && p.kind == HANGING && !p.id.contains('/') && ed::fits(k, p))
            .filter_map(|p| parse(&format!("{}:{:016x}={CEILING}", p.map, p.hash?)).ok())
            .collect();
        let mut all: Vec<Pick> = plan::plan("er-skull", Mix::Vanilla, d, &forced).unwrap();
        all.retain(|p| {
            let Some(a) = s.every.iter().find(|a| hash_of(a) == Some(p.hash)) else {
                return false;
            };
            let at: Vec<[f32; 3]> = arr.entry(p.map.clone()).or_insert_with(|| arrivals_of(rf, &p.map)).clone();
            ew::free(a, &s.seen) && crate::difficulty::extras::pos(a).is_some_and(|q| !clear || !covers(&at, q))
        });
        eprintln!("{} hanging Skulltulas forced to Wallmasters (Wallmaster can_be_randomly_placed {})", all.len(), k.can_be_randomly_placed);
        (0..CASES).map(|c| all.iter().skip(c).step_by(CASES).cloned().collect()).collect()
    }

    fn run(rf: &mut Romfs, picks: &[Pick], fixed: bool) -> (Vec<Out>, Vec<Wrote>) {
        let (all, _, _, _): ew::Done = ew::staged_with(rf, &none, picks, &[]).unwrap();
        let swaps: Vec<Wrote> = all.iter().flat_map(|x| x.1.iter().filter(|s| is_fix(&s.pick)).cloned()).collect();
        let outs: Vec<Out> = if fixed { fix(rf, &none, all).unwrap() } else { all.into_iter().map(|x| x.0).collect() };
        (outs, swaps)
    }

    fn judge(rf: &mut Romfs, outs: &[Out], swaps: &[Wrote]) -> (usize, Vec<String>) {
        let built: Map<String, Vec<u8>> = graphs(outs);
        let mut statics: Tree<String, Byml> = Tree::new();
        let mut moved: Map<(String, u64), usize> = Map::new();
        for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            for a in acts(&y).iter().filter(|a| gyaml(a) == CEILING) {
                *moved.entry((o.path.replace(DYNAMIC, STATIC), hash_of(a).unwrap())).or_insert(0) += 1;
            }
            if o.path.contains(STATIC) {
                statics.insert(o.path.clone(), y);
            }
        }
        let mut bad: Vec<String> = Vec::new();
        let mut seen: usize = 0;
        let hashes: Vec<u64> = swaps.iter().map(|s| s.pick.hash).collect();
        for s in swaps {
            let n: usize = moved.get(&(static_of(&s.file), s.pick.hash)).copied().unwrap_or(0);
            if n != 1 || !statics.get(&static_of(&s.file)).is_some_and(|y| acts(y).iter().any(|a| hash_of(a) == Some(s.pick.hash))) {
                bad.push(format!("{} {:x}: found {n} times and not once in the static map", s.file, s.pick.hash));
            }
        }
        for (p, y) in &statics {
            let map: String = p.rsplit('/').next().and_then(|n| n.strip_suffix(EXT)).and_then(|n| n.strip_suffix("_Static")).unwrap_or("").to_string();
            let g: Option<Ground> = ground::load(rf, &map).unwrap();
            let (n, b): (usize, Vec<String>) = problems(rf, y, Some(&built), &hashes, g.as_ref());
            seen += n;
            bad.extend(b.into_iter().map(|m| format!("{p}: {m}")));
        }
        (seen, bad)
    }

    #[test]
    fn the_unfixed_swap_leaves_the_wallmaster_in_the_dynamic_map_with_no_group_or_module() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut hit: bool = false;
        let cases: Vec<Vec<Pick>> = drawn(&mut rf, true);
        for (i, picks) in cases.iter().enumerate() {
            let (outs, swaps): (Vec<Out>, Vec<Wrote>) = run(&mut rf, picks, false);
            if swaps.is_empty() {
                continue;
            }
            let (_, bad): (usize, Vec<String>) = judge(&mut rf, &outs, &swaps);
            eprintln!("unfixed case {i}: {} swapped Wallmasters, {} problems, first: {:?}", swaps.len(), bad.len(), bad.first());
            assert!(bad.len() >= swaps.len(), "the check misses the old output");
            hit = true;
        }
        assert!(hit);
    }

    #[test]
    fn every_wallmaster_a_build_writes_is_static_in_one_group_with_a_logic_node_and_an_area_under_it() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut placed: usize = 0;
        let cases: Vec<Vec<Pick>> = drawn(&mut rf, true);
        for (i, picks) in cases.iter().enumerate() {
            let (outs, swaps): (Vec<Out>, Vec<Wrote>) = run(&mut rf, picks, true);
            let (seen, bad): (usize, Vec<String>) = judge(&mut rf, &outs, &swaps);
            eprintln!("case {i}: {} swapped Wallmasters, {seen} Wallmasters in static maps, {} problems", swaps.len(), bad.len());
            assert!(bad.is_empty(), "{i}: {bad:#?}");
            assert!(seen >= swaps.len());
            placed += swaps.len();
            let mut own: Vec<String> = outs.iter().filter(|o| o.path.ends_with(".ainb")).map(|o| o.path.clone()).collect();
            assert_eq!(own.len(), swaps.len());
            own.sort();
            own.dedup();
            assert_eq!(own.len(), swaps.len(), "two Wallmasters share a module");
        }
        assert!(placed > 0, "no Wallmaster was swapped in");
    }

    fn builds(rf: &mut Romfs, clear: bool) -> Vec<(usize, Vec<Out>, Vec<Wrote>)> {
        let cases: Vec<Vec<Pick>> = drawn(rf, clear);
        cases.iter().enumerate().map(|(i, picks)| {
            let (outs, swaps): (Vec<Out>, Vec<Wrote>) = run(rf, picks, true);
            (i, outs, swaps)
        }).collect()
    }

    fn arrival(a: &N) -> Option<[f32; 3]> {
        let n: &str = gyaml(a);
        let p: [f32; 3] = pos_of(a)?;
        if p[0].abs() < 0.01 && p[2].abs() < 0.01 {
            return None;
        }
        let named: bool = n == hz::ARRIVAL_ANCHOR && a.get("Name").and_then(|v| v.as_str()).is_some_and(|t| hz::ARRIVAL_NAMES.iter().any(|x| t.starts_with(x)));
        if hz::ARRIVALS.contains(&n) || named { Some(p) } else { None }
    }

    fn arrivals_of(rf: &mut Romfs, map: &str) -> Vec<[f32; 3]> {
        let mut out: Vec<[f32; 3]> = Vec::new();
        for f in files(rf).unwrap().into_iter().filter(|f| f.ends_with(EXT) && f.starts_with(&format!("Banc/{map}/"))) {
            let y: Byml = rf.read_byml(&f).unwrap();
            out.extend(acts(&y).iter().filter_map(arrival));
        }
        out
    }

    #[test]
    fn the_falling_ceiling_actors_of_the_game_all_name_their_room_and_stand_in_two_maps() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut by: BMap<String, Vec<N>> = BMap::new();
        for f in files(&rf).unwrap().into_iter().filter(|f| f.ends_with(EXT) && f.starts_with("Banc/")) {
            let Some(m) = hz::map_of(&f) else {
                continue;
            };
            let y: Byml = rf.read_byml(&f).unwrap();
            by.entry(m).or_default().extend(acts(&y).iter().cloned());
        }
        let mut seen: BMap<String, Vec<i32>> = BMap::new();
        for (m, all) in &by {
            for a in all.iter().filter(|a| gyaml(a).contains(FALLING)) {
                let r: Option<i32> = crate::difficulty::extras::room(a);
                assert!(r.is_some(), "{m}: a {} has no room", gyaml(a));
                seen.entry(m.clone()).or_default().extend(r);
            }
        }
        let maps: Vec<&str> = seen.keys().map(|m| m.as_str()).collect();
        assert_eq!(maps, vec!["ForestTemple", "ShadowTemple"]);
        assert_eq!(seen["ForestTemple"], vec![24]);
        assert!(!seen["ShadowTemple"].is_empty() && seen["ShadowTemple"].iter().all(|r| *r == 11), "{:?}", seen["ShadowTemple"]);
        let hung: usize = by["ForestTemple"].iter().filter(|a| gyaml(a) == HANGING && crate::difficulty::extras::room(a) == Some(24)).count();
        assert_eq!(hung, 3);
        assert!(by["ShadowTemple"].iter().all(|a| gyaml(a) != HANGING || !seen["ShadowTemple"].contains(&crate::difficulty::extras::room(a).unwrap_or(-1))));
    }

    #[test]
    fn two_wallmasters_that_would_share_a_module_are_refused() {
        let mut made: Vec<Names> = Vec::new();
        let a: Names = names("Test", 1);
        record(&mut made, a.clone()).unwrap();
        record(&mut made, names("Test", 2)).unwrap();
        assert!(record(&mut made, a).is_err());
        let mut b: Names = names("Test", 3);
        b.module = made[0].module.clone();
        assert!(record(&mut made, b).is_err());
        assert_eq!(made.len(), 2);
    }

    #[test]
    fn the_area_box_and_its_margin_decide_what_covers_an_arrival_point() {
        let p: [f32; 3] = [10.0, 5.0, -4.0];
        assert!(covers(&[[10.0 + SIZE[0] + MARGIN, 0.0, -4.0]], p));
        assert!(covers(&[[10.0, 0.0, -4.0 - SIZE[2] - MARGIN]], p));
        assert!(!covers(&[[10.0 + SIZE[0] + MARGIN + 0.01, 0.0, -4.0]], p));
        assert!(!covers(&[[10.0, 0.0, -4.0 + SIZE[2] + MARGIN + 0.01]], p));
        assert!(!covers(&[], p));
        assert!(covers(&[[10.0, 5.0 + SIZE[1] + MARGIN, -4.0]], p));
        assert!(!covers(&[[10.0, 5.0 + SIZE[1] + MARGIN + 0.01, -4.0]], p));
        assert!(covers(&[[10.0, 5.0 - CEILING_REACH - SIZE[1] - MARGIN, -4.0]], p));
        assert!(!covers(&[[10.0, 5.0 - CEILING_REACH - SIZE[1] - MARGIN - 0.01, -4.0]], p));
    }

    #[test]
    fn the_covers_predicate_agrees_with_an_independent_box_over_unfiltered_wallmaster_builds_and_no_build_code_keeps_an_area_off_an_arrival_point() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut by_map: Map<String, Vec<[f32; 3]>> = Map::new();
        let (mut total, mut bad, mut hit): (BMap<String, usize>, Vec<String>, usize) = (BMap::new(), Vec::new(), 0);
        for (i, outs, swaps) in builds(&mut rf, false) {
            *total.entry(format!("{i}")).or_insert(0) += swaps.len();
            for s in &swaps {
                let st: String = static_of(&s.file);
                let y: Byml = Byml::parse(&rf.zs.decompress(&outs.iter().find(|o| o.path == st).unwrap().z).unwrap()).unwrap();
                let p: [f32; 3] = acts(&y).iter().find(|a| hash_of(a) == Some(s.pick.hash)).and_then(|a| vec3(a, "Translate")).unwrap();
                let arr: &Vec<[f32; 3]> = by_map.entry(s.pick.map.clone()).or_insert_with(|| arrivals_of(&mut rf, &s.pick.map));
                let near: f32 = hz::nearest_arrival(arr, p);
                let area: Option<[f32; 3]> = acts(&y).iter().filter(|a| gyaml(a) == "Area").filter_map(|a| vec3(a, "Translate")).find(|c| c[0] == p[0] && c[2] == p[2]);
                let c: [f32; 3] = area.unwrap();
                let boxed: bool = arr.iter().any(|a| (a[0] - p[0]).abs() <= 3.2 + 10.0 && (a[2] - p[2]).abs() <= 10.29 + 10.0 && a[1] <= p[1] + 2.48 + 10.0 && a[1] >= p[1] - 11.0 - 2.48 - 10.0);
                let under: bool = arr.iter().any(|a| (a[0] - c[0]).abs() <= SIZE[0] && (a[1] - c[1]).abs() <= SIZE[1] && (a[2] - c[2]).abs() <= SIZE[2]);
                if boxed != covers(arr, p) {
                    let d: Vec<[f32; 2]> = arr.iter().map(|a| [(a[0] - p[0]).abs(), (a[2] - p[2]).abs()]).filter(|d| d[0] <= SIZE[0] + MARGIN && d[1] <= SIZE[2] + MARGIN).collect();
                    bad.push(format!("case {i} {} {:x}: nearest arrival {near:.1}, offsets x and z {d:?}", s.pick.map, s.pick.hash));
                }
                if boxed || under {
                    hit += 1;
                }
            }
        }
        eprintln!("{hit} of {} unfiltered swapped Wallmasters have an arrival point in or near their area: nothing in the build keeps them off it", total.values().sum::<usize>());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(total.values().sum::<usize>() > 0);
    }

    #[test]
    fn the_static_map_of_every_fixed_wallmaster_survives_a_parse_and_write_unchanged() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut maps: BMap<String, ()> = BMap::new();
        for (_, _, swaps) in builds(&mut rf, true) {
            for s in &swaps {
                maps.insert(static_of(&s.file), ());
            }
        }
        let listed: Vec<String> = files(&rf).unwrap();
        for f in listed.iter().filter(|f| f.ends_with(EXT) && f.contains(DYNAMIC) && listed.contains(&static_of(f))) {
            let y: Byml = rf.read_byml(f).unwrap();
            if acts(&y).iter().any(|a| gyaml(a) == HANGING) {
                maps.insert(static_of(f), ());
            }
        }
        let mut bad: Vec<String> = Vec::new();
        for p in maps.keys() {
            let (raw, _): (Vec<u8>, Option<u32>) = crate::difficulty::extras::raw(&mut rf, &none, p).unwrap();
            let back: Vec<u8> = Byml::parse(&raw).unwrap().write().unwrap();
            if back != raw {
                bad.push(format!("{p}: {} bytes in, {} out", raw.len(), back.len()));
            }
        }
        assert!(!maps.is_empty());
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
