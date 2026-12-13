use std::collections::{HashMap as Map, HashSet as Set};

use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::difficulty::encounters as enc;
use crate::enemy_rando::plan::Pick;
use crate::difficulty::extras::{files, fresh, gyaml, raw, EXT, SKIP_DIR};
use crate::enemy_rando::swap_ceiling::Wrote;
use crate::error::{Error, Res};
use crate::placement::hash_of;
use crate::qol::Have;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const KIND: &str = "Enemy_Scrub_Mad";
pub const LEAF: &str = enc::LEAF;
const SCRUBS: &[&str] = &["Enemy_Scrub_Mad", "Enemy_Scrub_Deku"];
const PRE: &str = "Enemy_Scrub_";
const END: &str = "_Leaf";
const GROUPS: &[&str] = &["FarDeleteGroups", "SimultaneousGroups"];

fn num(n: Option<&Node>) -> Option<u64> {
    match n {
        Some(Node::U64(x)) => Some(*x),
        Some(Node::I64(x)) => Some(*x as u64),
        _ => None,
    }
}

fn vec3_or(n: &Node, key: &str, d: [f32; 3]) -> [f32; 3] {
    v3(n, key).unwrap_or(d)
}

pub fn leaf_node(dst: u64, lh: u64, pos: [f32; 3], rot: [f32; 3], scale: Option<[f32; 3]>) -> Node {
    let mut leaf: Node = am::actor(LEAF, lh, pos, rot);
    let mut lk: Node = Node::Map(Vec::new());
    lk.set("Dst", Node::U64(dst));
    lk.set("Gyaml", Node::Str("Reference".to_string()));
    lk.set("Name", Node::Str("Reference".to_string()));
    lk.set("Src", Node::U64(lh));
    leaf.set("Links", Node::Arr(vec![lk]));
    if let Some(sc) = scale {
        leaf.set("Scale", am::floats(sc));
    }
    leaf
}

fn has_leaf(acts: &[Node], dst: u64) -> bool {
    acts.iter().filter(|a: &&Node| gyaml(a) == LEAF).any(|a: &Node| a.get("Links").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]).iter().any(|l: &Node| num(l.get("Dst")) == Some(dst)))
}

fn in_file(path: &str, p: &Pick) -> bool {
    path.starts_with(&format!("Banc/{}/", p.map))
}

pub fn attach(rf: &mut Romfs, picks: &[Pick], all: &mut [(Out, Vec<Wrote>)]) -> Res<()> {
    if !picks.iter().any(|p: &Pick| p.to == KIND) {
        return Ok(());
    }
    for (out, _) in all.iter_mut() {
        let want: Vec<u64> = picks.iter().filter(|p: &&Pick| p.to == KIND && in_file(&out.path, p)).map(|p: &Pick| p.hash).collect();
        if want.is_empty() {
            continue;
        }
        let raw: Vec<u8> = rf.zs.decompress(&out.z)?;
        let mut y: Byml = Byml::parse(&raw)?;
        let acts: &[Node] = y.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]);
        let mut seen: Map<u64, u32> = acts.iter().filter_map(hash_of).map(|h: u64| (h, 0u32)).collect();
        let mut need: Vec<(u64, [f32; 3], [f32; 3], Option<[f32; 3]>)> = Vec::new();
        let mut used: Set<u64> = Set::new();
        for a in acts {
            if gyaml(a) != KIND {
                continue;
            }
            let Some(h) = hash_of(a) else {
                continue;
            };
            if !want.contains(&h) || !used.insert(h) || has_leaf(acts, h) {
                continue;
            }
            let tr: [f32; 3] = vec3_or(a, "Translate", [0.0; 3]);
            let rt: [f32; 3] = vec3_or(a, "Rotate", [0.0; 3]);
            let sc: Option<[f32; 3]> = v3(a, "Scale");
            need.push((h, tr, rt, sc));
        }
        if need.is_empty() {
            continue;
        }
        let mut leaves: Vec<Node> = Vec::with_capacity(need.len());
        for (h, tr, rt, sc) in need {
            let mut rng: Rng = Rng::from_text(&format!("mad-scrub-leaf|{}|{h:016x}", out.path));
            let lh: u64 = fresh(&mut seen, &mut rng);
            leaves.push(leaf_node(h, lh, tr, rt, sc));
        }
        am::list(&mut y, "Actors")?.extend(leaves);
        let new: Vec<u8> = y.write()?;
        out.new = new.len();
        out.z = zs::compress_raw(&new, Some(BANC_DICT))?;
    }
    Ok(())
}

fn acts(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[])
}

fn owner(leaf: &str) -> Option<&'static str> {
    match leaf {
        "Enemy_Scrub_Mad_Leaf" => Some("Enemy_Scrub_Mad"),
        "Enemy_Scrub_Deku_Leaf" => Some("Enemy_Scrub_Deku"),
        _ => None,
    }
}

fn held(a: &Node) -> bool {
    gyaml(a).starts_with(PRE) && gyaml(a).ends_with(END)
}

fn leads(a: &Node, to: impl Fn(u64) -> bool) -> bool {
    a.get("Links").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter_map(|l| num(l.get("Dst"))).any(to)
}

fn scrubs(y: &Byml) -> Set<(u64, &str)> {
    acts(y).iter().map(|a| (hash_of(a), gyaml(a))).filter(|x| SCRUBS.contains(&x.1)).filter_map(|x| x.0.map(|h| (h, x.1))).collect()
}

fn strip(y: &mut Byml, changed: &Set<u64>) -> Res<Vec<u64>> {
    let live: Set<(u64, String)> = scrubs(y).into_iter().map(|(h, s)| (h, s.to_string())).collect();
    let gone: Vec<u64> = acts(y).iter().filter(|a| held(a) && leads(a, |d| changed.contains(&d)) && !owner(gyaml(a)).is_some_and(|s| leads(a, |d| live.contains(&(d, s.to_string()))))).filter_map(hash_of).collect();
    if gone.is_empty() {
        return Ok(gone);
    }
    let mine = |h: Option<u64>| -> bool { h.is_some_and(|h| gone.contains(&h)) };
    if let Some(l) = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()) {
        l.retain(|a| !mine(hash_of(a)));
    }
    if let Some(a) = acts(y).iter().find(|a| leads(a, |d| gone.contains(&d))) {
        return Err(Error::Msg(format!("enemy randomizer: {} still links to the leaf of a changed scrub", gyaml(a))));
    }
    for g in y.root.get_mut("AiGroups").and_then(|l| l.as_arr_mut()).into_iter().flatten() {
        if let Some(l) = g.get_mut("References").and_then(|l| l.as_arr_mut()) {
            l.retain(|r| !mine(num(r.get("Reference"))));
        }
    }
    for k in GROUPS {
        if let Some(l) = y.root.get_mut(k).and_then(|l| l.as_arr_mut()) {
            l.retain_mut(|g| {
                let Some(m) = g.as_arr_mut() else { return true };
                let n: usize = m.len();
                m.retain(|x| !mine(num(Some(x))));
                m.len() == n || m.len() > 1
            });
        }
    }
    Ok(gone)
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let none = |_: &str| -> Option<Vec<u8>> { None };
    let mut out: Vec<Out> = Vec::new();
    for f in files(rf)?.iter().filter(|f| f.ends_with(EXT) && !f.starts_with(SKIP_DIR)) {
        let van: Byml = Byml::parse(&raw(rf, &none, f)?.0)?;
        let was: Set<(u64, &str)> = scrubs(&van);
        if was.is_empty() {
            continue;
        }
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, f)?;
        let mut y: Byml = Byml::parse(&b)?;
        let changed: Set<u64> = was.difference(&scrubs(&y)).map(|x| x.0).collect();
        if strip(&mut y, &changed)?.is_empty() {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        out.push(Out { path: f.clone(), old: b.len(), new: new.len(), z: zs::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::enemy_rando::data::{self as ed, Age, Placement, Scope, Source as Src};
    use crate::enemy_rando::plan::Add;
    use crate::enemy_rando::write::{self as ew, Written};
    use crate::difficulty::extras::EXT;
    use crate::difficulty::{self as d, Opts};
    use crate::enemy_rando::swap_plando as sp;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    fn linked_leaves(y: &Byml, dst: u64) -> Vec<&Node> {
        y.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]).iter().filter(|a: &&Node| gyaml(a) == LEAF && a.get("Links").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]).iter().any(|l: &Node| num(l.get("Dst")) == Some(dst))).collect()
    }

    #[test]
    fn forced_mad_scrub_gets_one_linked_leaf_with_matching_pose_and_never_duplicates_existing() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let h: u64 = from.hash.unwrap();
        let pk: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: h, from: from.kind.clone(), to: KIND.to_string() };
        let w: Written = ew::write(&mut rf, &none, &[pk.clone()]).unwrap();
        let mut matched: usize = 0;
        for o in w.outs.iter().filter(|o: &&Out| o.path.ends_with(EXT)) {
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let acts: &[Node] = y.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]);
            if let Some(sc) = acts.iter().find(|a: &&Node| hash_of(a) == Some(h) && gyaml(a) == KIND) {
                let ls: Vec<&Node> = linked_leaves(&y, h);
                assert_eq!(ls.len(), 1, "{}", o.path);
                assert_eq!(v3(ls[0], "Translate"), v3(sc, "Translate"));
                assert_eq!(v3(ls[0], "Rotate"), v3(sc, "Rotate"));
                matched += 1;
            }
        }
        assert!(matched >= 1);
        let again: Written = ew::write(&mut rf, &none, &[pk]).unwrap();
        assert_eq!(w.outs.len(), again.outs.len());
        assert!(w.outs.iter().zip(again.outs.iter()).all(|(a, b): (&Out, &Out)| a.path == b.path && a.z == b.z));

        let same: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == KIND && p.can_be_swapped).unwrap();
        let sh: u64 = same.hash.unwrap();
        let spk: Pick = Pick { id: same.id.clone(), map: same.map.clone(), hash: sh, from: KIND.to_string(), to: KIND.to_string() };
        let sw: Written = ew::write(&mut rf, &none, &[spk]).unwrap();
        for o in sw.outs.iter().filter(|o: &&Out| o.path.ends_with(EXT)) {
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            if y.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap_or(&[]).iter().any(|a: &Node| hash_of(a) == Some(sh)) {
                assert_eq!(linked_leaves(&y, sh).len(), 1, "{}", o.path);
            }
        }
    }

    #[test]
    fn deku_scrub_swapped_to_mad_scrub_keeps_new_leaf_and_drops_deku_leaf_and_extra_gets_leaf() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let deku_path: &str = "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs";
        let y0: Byml = rf.read_byml(deku_path).unwrap();
        let acts0: &[Node] = y0.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap();
        let deku: &Node = acts0.iter().find(|a: &&Node| gyaml(a) == "Enemy_Scrub_Deku" && acts0.iter().any(|l: &Node| gyaml(l) == "Enemy_Scrub_Deku_Leaf" && l.get("Links").and_then(|k: &Node| k.as_arr()).unwrap_or(&[]).iter().any(|k: &Node| num(k.get("Dst")) == hash_of(a)))).unwrap();
        let dh: u64 = hash_of(deku).unwrap();
        let plan: Vec<sp::Entry> = vec![sp::Entry { map: Some("InsideTheDekuTree".to_string()), hash: dh, kind: KIND.to_string(), at: None, yaw: None }];
        let o: Opts = d::read(&crate::settings::Settings::default(), &mut Vec::new());
        let outs: Vec<Out> = d::stage_planned(&mut rf, &o, &none, "s", &plan, &mut Vec::new(), &mut false, false).unwrap();
        let out: &Out = outs.iter().find(|x: &&Out| x.path == deku_path).unwrap();
        let y1: Byml = Byml::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let acts1: &[Node] = y1.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap();
        assert_eq!(linked_leaves(&y1, dh).len(), 1);
        assert!(acts1.iter().filter(|a: &&Node| gyaml(a) == "Enemy_Scrub_Deku_Leaf").all(|a: &Node| a.get("Links").and_then(|k: &Node| k.as_arr()).unwrap_or(&[]).iter().all(|k: &Node| num(k.get("Dst")) != Some(dh))));

        let add: Add = Add { id: "extra-ms".to_string(), map: "InsideTheDekuTree".to_string(), age: Age::Both, room: Some(0), kind: KIND.to_string(), pos: [0.0, 0.0, 0.0], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        let xout: &Out = xs.iter().find(|x: &&Out| x.path == deku_path).unwrap();
        let y2: Byml = Byml::parse(&rf.zs.decompress(&xout.z).unwrap()).unwrap();
        let new_ms: &Node = y2.root.get("Actors").and_then(|l: &Node| l.as_arr()).unwrap().iter().find(|a: &&Node| gyaml(a) == KIND && v3(a, "Translate") == Some([0.0, 0.0, 0.0])).unwrap();
        assert_eq!(linked_leaves(&y2, hash_of(new_ms).unwrap()).len(), 1);
    }
}
