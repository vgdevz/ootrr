use std::collections::BTreeMap as BM;
use std::path::{Path as P, PathBuf as PB};

use crate::boss_souls::{of_tag, Boss, POSES};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::rows::{self, ACTOR_INFO};
use crate::romfs::Romfs;
use crate::rsizetable::{Rst, TABLE_PATH};
use crate::sarc;
use crate::zs;

pub const TOKEN: &str = "Obj_Token_Gold";
pub const TOKEN_INFO: &str = "?Component/ModelInfo/Obj_Token_Gold.engine__component__ModelInfo.bgyml";
pub const PREFIXES: [&str; 2] = ["Obj_Soul_", "Obj_OOTRR_Soul_"];
pub const MODEL_REF: &str = "ModelInfoRef";
pub const ELINK_REF: &str = "ELinkRef";
pub const ELINK_ROW: &str = "ELinkUserName";
pub const PROJECT_ROW: &str = "ModelProjectName";
pub const TOKEN_AS: &str = "?AS/Obj_Token_Gold.root.asb";
pub const AS_REF: &str = "ASRef";
pub const ROOT_BONE: &str = "Root";
pub const COMMON_ANIM: &str = "Item_Common_Animation";
pub const ANIM_REF: &str = "AnimationRef";
pub const ANIM_LIST: &str = "AnimationResources";
pub const HEART_BOTTOM: f32 = 0.06;
pub const SPIN_Y: f32 = 0.05;
pub const LIFTED: [&str; 2] = ["Rotate_Obj", "Rotate_Stoped"];
pub const SHELF_LIFTED: [&str; 0] = [];
pub const FSKA_AT: usize = 0x58;
pub const FSKA_SIZE: usize = 0x50;
pub const BONE_ANIM: usize = 0x38;
pub const BASE_ALL: u32 = 0x38;
pub const TRANSLATE_ZERO: u32 = 1 << 27;
pub const FIGURE_SIZE: f32 = 0.6;
pub const MODEL_SCALE: &str = "DebugModelScale";
pub const SKL_ROOT: &str = "Skl_Root";
pub const VARIATIONS: &str = "ModelVariationAnims";
pub const POSE_BITS: u32 = 0x0F00_0000;
pub const HEAPS: [&str; 2] = ["InstanceHeapSize", "PreActorRenderInfoHeapSize"];
pub const FMAB_ROW: &str = "ModelVariationFmabName";

pub fn figure_anim(tag: &str) -> String {
    format!("Obj_SoulFig_{tag}")
}

pub fn ground_anim(tag: &str) -> String {
    format!("Obj_SoulGnd_{tag}")
}

pub fn pose_copy(b: &Boss) -> String {
    format!("Obj_SoulPose_{}", if b.poses == POSES { "Dict" } else { b.tag })
}

pub fn dict_pack(actor: &str) -> String {
    format!("Pack/Actor/{actor}.pack.zs")
}

pub fn tag_of(pack: &str) -> Option<&'static str> {
    let rest: &str = PREFIXES.iter().find_map(|p| pack.strip_prefix(p))?;
    let boss: &str = crate::pickup_pack::kit::parent_of(rest).unwrap_or(rest);
    of_tag(boss).map(|b| b.tag)
}

pub fn pose_file(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

pub fn info_file(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn elink_file(name: &str) -> String {
    format!("Component/ELink/{name}.engine__component__ELinkParam.bgyml")
}

pub fn actor_file(name: &str) -> String {
    format!("Actor/{name}.engine__actor__ActorParam.bgyml")
}

fn rd(b: &[u8], at: usize) -> Res<u64> {
    let s: &[u8] = b.get(at..at + 8).ok_or(E::Format("soul model: the model file ends inside a field"))?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn text_at(b: &[u8], at: usize) -> Res<&[u8]> {
    let len: usize = b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or(E::Format("soul model: a name leaves the animation file"))?;
    b.get(at + 2..at + 2 + len).ok_or(E::Format("soul model: a name leaves the animation file"))
}

fn f32_at(b: &[u8], at: usize) -> Res<f32> {
    let s: &[u8] = b.get(at..at + 4).ok_or(E::Format("soul model: a value leaves the animation file"))?;
    Ok(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn put_f32(b: &mut [u8], at: usize, v: f32) -> Res<()> {
    b.get_mut(at..at + 4).ok_or(E::Format("soul model: a value leaves the animation file"))?.copy_from_slice(&v.to_le_bytes());
    Ok(())
}

fn u32_at(b: &[u8], at: usize) -> Res<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or(E::Format("soul model: a bone animation leaves the file"))
}

pub fn root_bases(b: &[u8]) -> Res<Vec<(String, usize, usize)>> {
    if b.get(0..4) != Some(b"FRES".as_slice()) {
        return Err(E::Format("soul model: the item animation is not a model resource"));
    }
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    let mut f: usize = rd(b, FSKA_AT)? as usize;
    while b.get(f..f + 4) == Some(b"FSKA".as_slice()) {
        let name: String = String::from_utf8_lossy(text_at(b, rd(b, f + 0x08)? as usize)?).to_string();
        let bones: usize = rd(b, f + 0x28)? as usize;
        let n: usize = b.get(f + 0x4C..f + 0x4E).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or(E::Format("soul model: an animation header leaves the file"))?;
        let mut found: bool = false;
        for i in 0..n {
            let e: usize = bones + i * BONE_ANIM;
            if text_at(b, rd(b, e)? as usize)? != ROOT_BONE.as_bytes() {
                continue;
            }
            let flags: u32 = u32_at(b, e + 0x28)?;
            if flags & BASE_ALL != BASE_ALL {
                return Err(E::Msg(format!("soul model: the Root bone of {name} has no full base pose, the game files differ")));
            }
            out.push((name.clone(), rd(b, e + 0x10)? as usize, e + 0x28));
            found = true;
        }
        if !found {
            return Err(E::Msg(format!("soul model: {name} does not move the Root bone, the game files differ")));
        }
        f += FSKA_SIZE;
    }
    if out.is_empty() {
        return Err(E::Format("soul model: the item animation holds no skeletal animation"));
    }
    Ok(out)
}

pub fn anim(raw: &[u8], scale: f32, lift: f32, which: &[&str]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    for (name, base, flags) in root_bases(raw)? {
        let lifted: bool = which.contains(&name.as_str());
        let f: u32 = u32_at(&b, flags)?;
        if lifted {
            b[flags..flags + 4].copy_from_slice(&(f & !TRANSLATE_ZERO).to_le_bytes());
        }
        for i in 0..3 {
            if f32_at(&b, base + 4 * i)? != 1.0 {
                return Err(E::Msg(format!("soul model: the Root bone of {name} is not at scale 1, the game files differ")));
            }
        }
        let y: usize = base + 32;
        let v: f32 = f32_at(&b, y)?;
        put_f32(&mut b, y, (v + if lifted { lift } else { 0.0 }) / scale)?;
    }
    Ok(b)
}

fn put(es: &mut Vec<sarc::Entry>, path: &str, root: Node, version: u16) -> Res<()> {
    sarc::set(es, path, Byml { root, version, big: false }.write()?);
    Ok(())
}

pub fn dress(rf: &mut Romfs, base: &P, names: &[String]) -> Res<Vec<String>> {
    let mut done: Vec<String> = Vec::new();
    let todo: Vec<(&String, &'static Boss)> = names.iter().filter_map(|n| tag_of(n).and_then(of_tag).map(|b| (n, b))).collect();
    if todo.is_empty() {
        return Ok(done);
    }
    let tp: PB = base.join(TABLE_PATH);
    let mut rst: Rst = Rst::parse(&rf.zs.decompress(&std::fs::read(&tp)?)?)?;
    let ap: PB = base.join(ACTOR_INFO);
    let az: Vec<u8> = std::fs::read(&ap)?;
    let mut table: Vec<u8> = rf.zs.decompress(&az)?;
    let mut poses: BM<&'static str, Pose> = BM::new();
    for (n, b) in todo {
        if !poses.contains_key(b.tag) {
            let p: Pose = figure_pose(rf, base, &mut rst, &table, b)?;
            poses.insert(b.tag, p);
        }
        let p: &Pose = poses.get(b.tag).ok_or(E::Format("soul model: a figure pose went missing"))?;
        let pk: String = crate::pickup_pack::pack_of(n);
        let pp: PB = base.join(&pk);
        let z: Vec<u8> = std::fs::read(&pp)?;
        let out: Vec<u8> = dress_figure_pack(&rf.zs.decompress(&z)?, n, b.tag, p, &TOKEN_WEAR)?;
        rst.set_size(&pk, crate::pickup_pack::sizes::pack_size(out.len())?)?;
        std::fs::write(&pp, zs::compress_raw(&out, zs::dict_of(&z))?)?;
        table = dress_figure_row(&table, n, b.tag, p, &TOKEN_WEAR)?;
        done.push(n.clone());
    }
    std::fs::write(&ap, zs::compress_raw(&table, zs::dict_of(&az))?)?;
    std::fs::write(&tp, rst.to_zs()?)?;
    Ok(done)
}

pub fn figure_pose(rf: &mut Romfs, base: &P, rst: &mut Rst, table: &[u8], b: &Boss) -> Res<Pose> {
    let p: Pose = read_pose(&rf.zs.decompress(&rf.read(&dict_pack(b.dict))?)?, table, b)?;
    let path: String = pose_file(&figure_anim(b.tag));
    let out: PB = base.join(&path);
    if out.is_file() {
        return Ok(p);
    }
    let common: String = pose_file(COMMON_ANIM);
    let cz: Vec<u8> = rf.read(&common)?;
    let pz: Vec<u8> = rf.read(&pose_file(b.poses))?;
    let size: u32 = rst.get(&common).ok_or_else(|| E::Msg(format!("soul model: the size table has no entry for {common}")))?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    for (to, lift, which) in [(path, 0.0, SHELF_LIFTED.as_slice()), (pose_file(&ground_anim(b.tag)), p.ground_lift()?, LIFTED.as_slice())] {
        let raw: Vec<u8> = figure_anim_file(&rf.zs.decompress(&cz)?, &rf.zs.decompress(&pz)?, &p, lift, which)?;
        rst.set_size(&to, size)?;
        std::fs::write(base.join(&to), zs::compress_raw(&raw, zs::dict_of(&cz))?)?;
    }
    let copy: String = pose_file(&pose_copy(b));
    let cp: PB = base.join(&copy);
    if !cp.is_file() {
        let src: String = pose_file(b.poses);
        let size: u32 = rst.get(&src).ok_or_else(|| E::Msg(format!("soul model: the size table has no entry for {src}")))?;
        rst.set_size(&copy, size)?;
        std::fs::write(&cp, zs::compress_raw(&unroot(&rf.zs.decompress(&pz)?)?, zs::dict_of(&pz))?)?;
    }
    Ok(p)
}

pub fn unroot(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    if b.get(0..4) != Some(b"FRES".as_slice()) {
        return Err(E::Format("soul model: the pose file is not a model resource"));
    }
    let mut hit: usize = 0;
    let mut f: usize = rd(raw, FSKA_AT)? as usize;
    while raw.get(f..f + 4) == Some(b"FSKA".as_slice()) {
        let own: u64 = rd(raw, f + 0x08)?;
        let bones: usize = rd(raw, f + 0x28)? as usize;
        let n: usize = raw.get(f + 0x4C..f + 0x4E).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or(E::Format("soul model: an animation header leaves the file"))?;
        for i in 0..n {
            let e: usize = bones + i * BONE_ANIM;
            if text_at(raw, rd(raw, e)? as usize)? == ROOT_BONE.as_bytes() {
                b[e..e + 8].copy_from_slice(&own.to_le_bytes());
                hit += 1;
            }
        }
        f += FSKA_SIZE;
    }
    if hit == 0 {
        return Err(E::Format("soul model: the pose file never moves the Root bone, the game files differ"));
    }
    Ok(b)
}

pub fn sources() -> Vec<String> {
    let mut v: Vec<String> = vec![pose_file(COMMON_ANIM), pose_file(POSES)];
    v.extend(crate::boss_souls::all().map(|b| dict_pack(b.dict)));
    for b in crate::boss_souls::all() {
        let p: String = pose_file(b.poses);
        if !v.contains(&p) {
            v.push(p);
        }
    }
    v
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    pub project: String,
    pub fmdb: String,
    pub variations: Node,
    pub anims: Vec<String>,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub heaps: [u32; 2],
    pub pose: String,
    pub below: f32,
}

impl Pose {
    pub fn scale(&self) -> Res<f32> {
        let big: f32 = (0..3).map(|i| self.max[i] - self.min[i]).fold(0.0, f32::max);
        if !(big > 0.0) {
            return Err(E::Msg(format!("soul model: the figure {} has no size", self.fmdb)));
        }
        Ok(FIGURE_SIZE / big)
    }

    pub fn ground_lift(&self) -> Res<f32> {
        Ok(HEART_BOTTOM - SPIN_Y - self.min[1] * self.scale()? + self.below)
    }
}

fn unpacked(path: &str) -> String {
    let p: &str = path.strip_prefix("Work/").unwrap_or(path);
    match p.strip_suffix(".gyml") {
        Some(x) => format!("{x}.bgyml"),
        None => p.to_string(),
    }
}

fn xyz(n: Option<&Node>) -> Option<[f32; 3]> {
    let f = |k: &str| -> Option<f32> {
        match n?.get(k)? {
            Node::F32(v) => Some(*v),
            _ => None,
        }
    };
    Some([f("X")?, f("Y")?, f("Z")?])
}

fn heap(n: Option<&Node>) -> Option<u32> {
    match n? {
        Node::U32(v) => Some(*v),
        Node::I32(v) => u32::try_from(*v).ok(),
        _ => None,
    }
}

fn projects(n: Option<&Node>) -> Vec<String> {
    n.and_then(Node::as_arr).unwrap_or(&[]).iter().filter_map(|e| e.get(PROJECT_ROW).and_then(Node::as_str)).map(str::to_string).collect()
}

pub fn read_pose(pack: &[u8], table: &[u8], b: &Boss) -> Res<Pose> {
    let es: Vec<sarc::Entry> = sarc::parse(pack)?;
    let own_entry: &sarc::Entry = sarc::get(&es, &info_file(b.dict))
        .or_else(|| {
            let p: String = sarc::get(&es, &actor_file(b.dict))
                .and_then(|e| Byml::parse(&e.data).ok())
                .and_then(|y| y.root.get("Components").and_then(|c| c.get(MODEL_REF)).and_then(Node::as_str).map(unpacked))?;
            sarc::get(&es, &p)
        })
        .or_else(|| es.iter().find(|e| e.name.starts_with("Component/ModelInfo/") && e.name.ends_with("_Dictionary.engine__component__ModelInfo.bgyml")))
        .ok_or_else(|| E::Msg(format!("soul model: {} has no model info", b.dict)))?;
    let own: Byml = Byml::parse(&own_entry.data)?;
    let mut variations: Node = own.root.get(VARIATIONS).cloned().ok_or_else(|| E::Msg(format!("soul model: {} has no pose", b.dict)))?;
    let from: String = format!("/{}/output/", b.poses);
    let to: String = format!("/{}/output/", pose_copy(b));
    let mut moved: usize = 0;
    if let Some(l) = variations.as_arr_mut() {
        for v in l.iter_mut() {
            let Some(s) = v.get("Fmab").and_then(Node::as_str).filter(|s| s.contains(&from)).map(|s| s.replacen(&from, &to, 1)) else {
                continue;
            };
            v.set("Fmab", Node::Str(s));
            moved += 1;
        }
    }
    if moved == 0 {
        return Err(E::Msg(format!("soul model: {} takes no pose from {}", b.dict, b.poses)));
    }
    let pose: String = variations
        .as_arr()
        .and_then(|v| v.iter().find_map(|x| x.get("Fmab").and_then(Node::as_str).filter(|s| s.ends_with(".fskb"))))
        .ok_or_else(|| E::Msg(format!("soul model: {} has no skeletal pose", b.dict)))?
        .to_string();
    let parts: Vec<&str> = pose.rsplit('/').collect();
    if parts.len() < 3 || parts[1] != "output" || parts[2] != pose_copy(b) {
        return Err(E::Msg(format!("soul model: the pose of {} is not in {}", b.dict, b.poses)));
    }
    let pose: String = parts[0].strip_suffix(".fskb").map(str::to_string).ok_or_else(|| E::Msg(format!("soul model: {} has no skeletal pose", b.dict)))?;
    let mut info: Node = own.root.clone();
    let mut hops: usize = 0;
    while info.get("FmdbName").is_none() {
        let up: String = info.get("$parent").and_then(Node::as_str).map(unpacked).ok_or_else(|| E::Msg(format!("soul model: {} names no model", b.dict)))?;
        info = Byml::parse(&sarc::get(&es, &up).ok_or_else(|| E::Msg(format!("soul model: {} lacks {up}", b.dict)))?.data)?.root;
        hops += 1;
        if hops > 4 {
            return Err(E::Msg(format!("soul model: the model info of {} goes too deep", b.dict)));
        }
    }
    let name = |k: &str| -> Res<String> { info.get(k).and_then(Node::as_str).map(str::to_string).ok_or_else(|| E::Msg(format!("soul model: {} has no {k}", b.dict))) };
    let (project, fmdb): (String, String) = (name(PROJECT_ROW)?, name("FmdbName")?);
    let y: Byml = Byml::parse(table)?;
    let row: &Node = y.root.as_arr().and_then(|l| l.iter().find(|x| rows::id(x) == Some(b.dict))).ok_or_else(|| E::Msg(format!("soul model: {} has no actor row", b.dict)))?;
    if row.get(PROJECT_ROW).and_then(Node::as_str) != Some(project.as_str()) {
        return Err(E::Msg(format!("soul model: the actor row of {} names another model", b.dict)));
    }
    let min: [f32; 3] = xyz(row.get("ModelAabbMin")).ok_or_else(|| E::Msg(format!("soul model: {} has no size", b.dict)))?;
    let max: [f32; 3] = xyz(row.get("ModelAabbMax")).ok_or_else(|| E::Msg(format!("soul model: {} has no size", b.dict)))?;
    let heaps: [u32; 2] = [heap(row.get(HEAPS[0])).unwrap_or(0), heap(row.get(HEAPS[1])).unwrap_or(0)];
    let mut anims: Vec<String> = projects(row.get(ANIM_LIST));
    if !anims.iter().any(|a| a == POSES) {
        return Err(E::Msg(format!("soul model: {} does not load the figure poses", b.dict)));
    }
    if !anims.iter().any(|a| a == b.poses) {
        return Err(E::Msg(format!("soul model: {} does not load {}", b.dict, b.poses)));
    }
    for a in anims.iter_mut() {
        if a == b.poses {
            *a = pose_copy(b);
        }
    }
    Ok(Pose { project, fmdb, variations, anims, min, max, heaps, pose, below: b.below })
}

fn bone_base(b: &[u8], fska: &str, bone: &str) -> Res<(usize, usize)> {
    if b.get(0..4) != Some(b"FRES".as_slice()) {
        return Err(E::Format("soul model: the pose file is not a model resource"));
    }
    let mut f: usize = rd(b, FSKA_AT)? as usize;
    while b.get(f..f + 4) == Some(b"FSKA".as_slice()) {
        if text_at(b, rd(b, f + 0x08)? as usize)? == fska.as_bytes() {
            let bones: usize = rd(b, f + 0x28)? as usize;
            let n: usize = b.get(f + 0x4C..f + 0x4E).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or(E::Format("soul model: an animation header leaves the file"))?;
            for i in 0..n {
                let e: usize = bones + i * BONE_ANIM;
                if text_at(b, rd(b, e)? as usize)? == bone.as_bytes() {
                    return Ok((rd(b, e + 0x10)? as usize, e + 0x28));
                }
            }
            return Err(E::Msg(format!("soul model: {fska} does not hold {bone}")));
        }
        f += FSKA_SIZE;
    }
    Err(E::Msg(format!("soul model: no animation {fska}")))
}

pub fn figure_anim_file(common: &[u8], poses: &[u8], p: &Pose, lift: f32, which: &[&str]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = anim(common, p.scale()?, lift, which)?;
    let (from, from_flags): (usize, usize) = bone_base(poses, &p.pose, SKL_ROOT)?;
    let pf: u32 = u32_at(poses, from_flags)?;
    if pf & BASE_ALL != BASE_ALL {
        return Err(E::Msg(format!("soul model: the {SKL_ROOT} pose of {} has no full base", p.pose)));
    }
    let vals: Vec<u8> = poses.get(from..from + 40).map(|s| s.to_vec()).ok_or(E::Format("soul model: the pose leaves the file"))?;
    let names: Vec<String> = root_bases(common)?.into_iter().map(|(n, _, _)| n).collect();
    for n in names {
        let (to, to_flags): (usize, usize) = bone_base(&b, &n, SKL_ROOT)?;
        let f: u32 = u32_at(&b, to_flags)?;
        if f & BASE_ALL != BASE_ALL || b.get(to_flags + 6).copied() != Some(0) {
            return Err(E::Msg(format!("soul model: the {SKL_ROOT} track of {n} moves, the game files differ")));
        }
        b[to..to + 40].copy_from_slice(&vals);
        b[to_flags..to_flags + 4].copy_from_slice(&((f & !POSE_BITS) | (pf & POSE_BITS)).to_le_bytes());
    }
    Ok(b)
}

fn cube(v: f32) -> Node {
    Node::Map(["X", "Y", "Z"].iter().map(|k| (k.to_string(), Node::F32(v))).collect())
}

fn swap_anims(list: &mut Vec<Node>, own: &str, extra: &[String]) -> Res<()> {
    let mut hit: bool = false;
    for e in list.iter_mut() {
        if e.get(PROJECT_ROW).and_then(Node::as_str) == Some(COMMON_ANIM) {
            e.set(PROJECT_ROW, Node::Str(own.to_string()));
            hit = true;
        }
    }
    if !hit {
        return Err(E::Msg(format!("soul model: the animation list lacks {COMMON_ANIM}")));
    }
    for a in extra {
        if !projects(Some(&Node::Arr(list.clone()))).contains(a) {
            let mut n: Node = Node::Map(Vec::new());
            n.set(PROJECT_ROW, Node::Str(a.clone()));
            list.push(n);
        }
    }
    Ok(())
}

pub struct Wear {
    pub info: &'static str,
    pub model: &'static str,
    pub token: bool,
}

pub const TOKEN_WEAR: Wear = Wear { info: TOKEN_INFO, model: TOKEN, token: true };

pub fn shelf_anims(list: &mut [Node]) -> bool {
    let mut hit: bool = false;
    for e in list.iter_mut() {
        let tag: Option<String> = crate::boss_souls::all().map(|b| b.tag).find(|t| e.get(PROJECT_ROW).and_then(Node::as_str) == Some(ground_anim(t).as_str())).map(str::to_string);
        if let Some(t) = tag {
            e.set(PROJECT_ROW, Node::Str(figure_anim(&t)));
            hit = true;
        }
    }
    hit
}

fn worn_anim(tag: &str, w: &Wear) -> String {
    if w.token {
        ground_anim(tag)
    } else {
        figure_anim(tag)
    }
}

pub fn dress_figure_pack(raw: &[u8], name: &str, tag: &str, p: &Pose, w: &Wear) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let a: String = actor_file(name);
    let e: &sarc::Entry = sarc::get(&es, &a).ok_or_else(|| E::Msg(format!("soul model: {name} has no actor parameter file")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    let version: u16 = y.version;
    let c: &mut Node = y.root.get_mut("Components").ok_or_else(|| E::Msg(format!("soul model: {name} has no components")))?;
    if c.get(MODEL_REF).and_then(|v| v.as_str()) != Some(w.info) {
        return Err(E::Msg(format!("soul model: {name} does not wear the {} model", w.model)));
    }
    let src: String = w.info.trim_start_matches('?').to_string();
    let info: Vec<u8> = sarc::get(&es, &src).ok_or_else(|| E::Msg(format!("soul model: {name} lacks the {} model info", w.model)))?.data.clone();
    let mut iy: Byml = Byml::parse(&info)?;
    if !iy.root.set(PROJECT_ROW, Node::Str(p.project.clone())) || !iy.root.set("FmdbName", Node::Str(p.fmdb.clone())) || !iy.root.set(VARIATIONS, p.variations.clone()) || !iy.root.set(MODEL_SCALE, cube(p.scale()?)) {
        return Err(E::Msg(format!("soul model: the {} model info is not a map", w.model)));
    }
    c.set(MODEL_REF, Node::Str(format!("?{}", info_file(name))));
    if w.token && crate::pickup_pack::kit::parent_of(name).is_none() {
        c.set(AS_REF, Node::Str(TOKEN_AS.to_string()));
    }
    if w.token {
        c.set(ELINK_REF, Node::Str(format!("?{}", elink_file(name))));
    }
    let at: String = c.get(ANIM_REF).and_then(|v| v.as_str()).map(|v| v.trim_start_matches('?').to_string()).ok_or_else(|| E::Msg(format!("soul model: {name} names no animation list")))?;
    let mut ay: Byml = Byml::parse(&sarc::get(&es, &at).ok_or_else(|| E::Msg(format!("soul model: {name} lacks its animation list")))?.data)?;
    let list: &mut Vec<Node> = ay.root.get_mut(ANIM_LIST).and_then(|l| l.as_arr_mut()).ok_or_else(|| E::Msg(format!("soul model: the animation list of {name} is not a list")))?;
    swap_anims(list, &worn_anim(tag, w), &p.anims)?;
    put(&mut es, &info_file(name), iy.root, iy.version)?;
    if w.token {
        let mut el: Node = Node::Map(Vec::new());
        el.set("UserName", Node::Str(TOKEN.to_string()));
        put(&mut es, &elink_file(name), el, version)?;
    }
    put(&mut es, &at, ay.root, ay.version)?;
    sarc::set(&mut es, &a, y.write()?);
    sarc::write(&es)
}

pub fn dress_figure_row(raw: &[u8], name: &str, tag: &str, p: &Pose, w: &Wear) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let k: f32 = p.scale()?;
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("soul model: the actor table is not a row list"))?;
    let row: &mut Node = list.iter_mut().find(|x| rows::id(x) == Some(name)).ok_or_else(|| E::Msg(format!("soul model: {name} has no actor row")))?;
    if row.get("FmdbName").and_then(|v| v.as_str()) != Some(w.model) {
        return Err(E::Msg(format!("soul model: the actor row of {name} names another model")));
    }
    row.set(PROJECT_ROW, Node::Str(p.project.clone()));
    row.set("FmdbName", Node::Str(p.fmdb.clone()));
    row.set(MODEL_SCALE, cube(k));
    for (key, v) in [("ModelAabbMin", p.min), ("ModelAabbMax", p.max)] {
        let mut m: Node = Node::Map(Vec::new());
        for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
            m.set(axis, Node::F32(v[i] * k));
        }
        row.set(key, m);
    }
    for (i, key) in HEAPS.iter().enumerate() {
        let have: u32 = heap(row.get(key)).unwrap_or(0);
        row.set(key, Node::U32(have.max(p.heaps[i])));
    }
    if let Some(l) = row.get_mut(ANIM_LIST).and_then(Node::as_arr_mut) {
        swap_anims(l, &worn_anim(tag, w), &p.anims)?;
    }
    if w.token {
        row.set(ELINK_ROW, Node::Str(TOKEN.to_string()));
    } else {
        row.remove(FMAB_ROW);
    }
    y.write()
}

pub fn report(done: &[String]) -> String {
    format!("Boss souls on the ground, on shelves and on Gold Skulltulas wear a small figure of the boss: {}.", done.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_souls::BOSSES;

    const ANIMS: &str = "Component/AnimationParam/Obj_Soul_Gohma.engine__component__AnimationParam.bgyml";
    const KIT_AS: &str = "?AS/Item_Common.root.asb";

    fn pack_named(name: &str, model: &str) -> Vec<u8> {
        let mut c: Node = Node::Map(Vec::new());
        c.set(MODEL_REF, Node::Str(model.to_string()));
        c.set(AS_REF, Node::Str(KIT_AS.to_string()));
        c.set(ANIM_REF, Node::Str(format!("?{ANIMS}")));
        let pr = |n: &str| Node::Map(vec![(PROJECT_ROW.to_string(), Node::Str(n.to_string()))]);
        let mut an: Node = Node::Map(Vec::new());
        an.set(ANIM_LIST, Node::Arr(vec![pr(COMMON_ANIM), pr("Obj_Token_Gold_Animation")]));
        let mut a: Node = Node::Map(Vec::new());
        a.set("Components", c);
        let mut info: Node = Node::Map(Vec::new());
        info.set("FmdbName", Node::Str(TOKEN.to_string()));
        info.set(PROJECT_ROW, Node::Str(TOKEN.to_string()));
        let es: Vec<sarc::Entry> = vec![
            sarc::Entry { name: actor_file(name), data: Byml { root: a, version: 7, big: false }.write().unwrap() },
            sarc::Entry { name: TOKEN_INFO.trim_start_matches('?').to_string(), data: Byml { root: info, version: 7, big: false }.write().unwrap() },
            sarc::Entry { name: ANIMS.to_string(), data: Byml { root: an, version: 7, big: false }.write().unwrap() },
        ];
        sarc::write(&es).unwrap()
    }

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Romfs::open(&p).ok()
    }

    fn pose_of(rf: &mut Romfs, b: &Boss) -> Pose {
        let pack: Vec<u8> = rf.zs.decompress(&rf.read(&dict_pack(b.dict)).unwrap()).unwrap();
        let table: Vec<u8> = rf.zs.decompress(&rf.read(ACTOR_INFO).unwrap()).unwrap();
        read_pose(&pack, &table, b).unwrap()
    }

    #[test]
    fn tag_of_matches_soul_and_kit_packs_only() {
        assert_eq!(tag_of("Obj_Soul_Gohma"), Some("Gohma"));
        assert_eq!(tag_of("Obj_OOTRR_Soul_Ganon"), Some("Ganon"));
        assert_eq!(tag_of("Obj_OOTRR_Soul_Volvagia_GH"), Some("Volvagia"));
        assert_eq!(tag_of("Obj_OOTRR_Soul_Bongo_GS"), Some("Bongo"));
        assert_eq!(tag_of("Obj_OOTRR_Soul__GS"), None);
        assert_eq!(tag_of("Obj_Soul_Nobody"), None);
        assert_eq!(tag_of("Obj_Token_Gold"), None);
    }

    #[test]
    fn every_figure_reads_its_boss_model_pose_and_size_from_the_hall() {
        let Some(mut rf) = real() else { return };
        for b in &BOSSES {
            let p: Pose = pose_of(&mut rf, b);
            assert!(rf.read(&format!("Model/{}.{}.bfres.zs", p.project, p.fmdb)).is_ok(), "{} model", b.tag);
            assert!(p.anims.iter().any(|a| *a == pose_copy(b)) && !p.anims.iter().any(|a| a == b.poses), "{} {:?}", b.tag, p.anims);
            let k: f32 = p.scale().unwrap();
            let big: f32 = (0..3).map(|i| (p.max[i] - p.min[i]) * k).fold(0.0, f32::max);
            assert!((big - FIGURE_SIZE).abs() < 1e-4, "{} {big}", b.tag);
            assert!(p.pose.starts_with(&p.project) || p.pose == "DictionaryPose" || p.project.contains("PhantomGanon") || p.project.contains("Ganondorf"), "{} {}", b.tag, p.pose);
            assert!(figure_anim(b.tag).len() <= 25);
        }
        let g: Pose = pose_of(&mut rf, &BOSSES[0]);
        assert_eq!((g.project.as_str(), g.fmdb.as_str(), g.pose.as_str()), ("Enemy_DungeonBoss_Gohma", "Enemy_DungeonBoss_Gohma", "Enemy_DungeonBoss_Gohma_EnemyDictionary"));
        assert!((g.scale().unwrap() - 0.075).abs() < 0.002, "{}", g.scale().unwrap());
    }

    #[test]
    fn the_figure_spin_takes_the_hall_pose_on_skl_root_and_changes_nothing_else() {
        let Some(mut rf) = real() else { return };
        let common: Vec<u8> = rf.zs.decompress(&rf.read(&pose_file(COMMON_ANIM)).unwrap()).unwrap();
        for b in &BOSSES {
            let poses: Vec<u8> = rf.zs.decompress(&rf.read(&pose_file(b.poses)).unwrap()).unwrap();
            let p: Pose = pose_of(&mut rf, b);
            let scaled: Vec<u8> = anim(&common, p.scale().unwrap(), 0.0, &SHELF_LIFTED).unwrap();
            let out: Vec<u8> = figure_anim_file(&common, &poses, &p, 0.0, &SHELF_LIFTED).unwrap();
            assert_eq!(out.len(), common.len());
            let (pb, pf): (usize, usize) = bone_base(&poses, &p.pose, SKL_ROOT).unwrap();
            let mut allowed: Vec<std::ops::Range<usize>> = Vec::new();
            for (n, _, _) in root_bases(&common).unwrap() {
                let (at, fl): (usize, usize) = bone_base(&out, &n, SKL_ROOT).unwrap();
                assert_eq!(out[at..at + 40], poses[pb..pb + 40], "{n}");
                assert_eq!(u32_at(&out, fl).unwrap() & POSE_BITS, u32_at(&poses, pf).unwrap() & POSE_BITS, "{n}");
                assert_eq!(u32_at(&out, fl).unwrap() & !POSE_BITS, u32_at(&scaled, fl).unwrap() & !POSE_BITS, "{n}");
                allowed.push(at..at + 40);
                allowed.push(fl..fl + 4);
            }
            for (i, (x, y)) in scaled.iter().zip(&out).enumerate() {
                if x != y {
                    assert!(allowed.iter().any(|r| r.contains(&i)), "{} byte {i:#x} changed", b.tag);
                }
            }
        }
    }

    #[test]
    fn a_shelf_figure_stands_on_the_board_in_every_clip_the_shop_plays_and_the_ground_file_is_untouched() {
        let Some(mut rf) = real() else { return };
        let common: Vec<u8> = rf.zs.decompress(&rf.read(&pose_file(COMMON_ANIM)).unwrap()).unwrap();
        for b in &BOSSES {
            let poses: Vec<u8> = rf.zs.decompress(&rf.read(&pose_file(b.poses)).unwrap()).unwrap();
            let p: Pose = pose_of(&mut rf, b);
            let shelf: Vec<u8> = figure_anim_file(&common, &poses, &p, 0.0, &SHELF_LIFTED).unwrap();
            let ground: Vec<u8> = figure_anim_file(&common, &poses, &p, p.ground_lift().unwrap(), &LIFTED).unwrap();
            let y = |raw: &[u8], n: &str| -> (f32, u32) {
                let (_, at, fl): (String, usize, usize) = root_bases(raw).unwrap().into_iter().find(|x| x.0 == n).unwrap();
                (f32_at(raw, at + 32).unwrap(), u32_at(raw, fl).unwrap() & TRANSLATE_ZERO)
            };
            let height = |raw: &[u8], n: &str| -> f32 {
                let (v, z): (f32, u32) = y(raw, n);
                if z == 0 { v } else { 0.0 }
            };
            let k: f32 = p.scale().unwrap();
            for n in ["Rotate_Obj", "Rotate_Stoped", "Rotate_GetDemo"] {
                let (s, c): ((f32, u32), (f32, u32)) = (y(&shelf, n), y(&common, n));
                assert!((s.0 * k - c.0).abs() < 1e-5 && s.1 == c.1, "{} {n} keeps the game's own height and zero flag", b.tag);
            }
            let up: f32 = y(&ground, "Rotate_Obj").0 * k;
            assert!((up - SPIN_Y - p.ground_lift().unwrap()).abs() < 1e-4, "{} {up}", b.tag);
            for raw in [&shelf, &ground] {
                for (n, at, _) in root_bases(raw).unwrap() {
                    assert!((0..3).all(|i| f32_at(raw, at + 4 * i).unwrap() == 1.0), "{} {n} leaves the size to the model info", b.tag);
                }
            }
            assert_eq!(height(&shelf, "Rotate_Stoped"), 0.0, "{}", b.tag);
            assert_eq!(height(&shelf, "Rotate_GetDemo"), 0.0, "{}", b.tag);
            let demo: (f32, u32) = y(&ground, "Rotate_GetDemo");
            assert_eq!(demo, y(&common, "Rotate_GetDemo"), "{} the ground file keeps the game's own GetDemo", b.tag);
            assert_ne!(demo.1, 0, "{}", b.tag);
        }
    }

    fn tracks(b: &[u8], fska: &str) -> Vec<String> {
        let mut f: usize = rd(b, FSKA_AT).unwrap() as usize;
        while b.get(f..f + 4) == Some(b"FSKA".as_slice()) {
            if text_at(b, rd(b, f + 0x08).unwrap() as usize).unwrap() == fska.as_bytes() {
                let bones: usize = rd(b, f + 0x28).unwrap() as usize;
                let n: usize = u16::from_le_bytes([b[f + 0x4C], b[f + 0x4D]]) as usize;
                return (0..n).map(|i| String::from_utf8_lossy(text_at(b, rd(b, bones + i * BONE_ANIM).unwrap() as usize).unwrap()).to_string()).collect();
            }
            f += FSKA_SIZE;
        }
        panic!("no {fska}");
    }

    #[test]
    fn the_hall_pose_a_figure_wears_leaves_the_root_bone_to_the_spin() {
        let Some(mut rf) = real() else { return };
        let common: Vec<u8> = rf.read_zs(&pose_file(COMMON_ANIM)).unwrap();
        let spin: Vec<String> = tracks(&common, "Rotate_Obj");
        assert!(spin.contains(&ROOT_BONE.to_string()), "{spin:?}");
        for b in &BOSSES {
            let p: Pose = pose_of(&mut rf, b);
            let raw: Vec<u8> = rf.read_zs(&pose_file(b.poses)).unwrap();
            assert!(tracks(&raw, &p.pose).iter().any(|t| t == ROOT_BONE), "{}", b.tag);
            let fskb: Vec<&str> = p.variations.as_arr().unwrap().iter().filter_map(|x| x.get("Fmab").and_then(Node::as_str)).filter(|s| s.ends_with(".fskb")).collect();
            assert_eq!(fskb.len(), 1, "{}", b.tag);
            assert!(fskb[0].contains(&format!("/{}/output/", pose_copy(b))), "{} {}", b.tag, fskb[0]);
            let out: Vec<u8> = unroot(&raw).unwrap();
            assert_eq!(out.len(), raw.len());
            let had: Vec<String> = tracks(&raw, &p.pose);
            let has: Vec<String> = tracks(&out, &p.pose);
            assert!(!has.iter().any(|t| t == ROOT_BONE), "{}", b.tag);
            for (x, y) in had.iter().zip(&has) {
                assert!(x == y || (x == ROOT_BONE && *y == p.pose), "{} {x} {y}", b.tag);
            }
            assert_eq!(bone_base(&out, &p.pose, SKL_ROOT).unwrap(), bone_base(&raw, &p.pose, SKL_ROOT).unwrap());
        }
    }

    #[test]
    fn a_figure_soul_wears_the_boss_model_pose_and_scaled_spin_in_its_pack_and_row() {
        let Some(mut rf) = real() else { return };
        let b: &Boss = &BOSSES[0];
        let p: Pose = pose_of(&mut rf, b);
        let name: &str = "Obj_Soul_Gohma";
        let out: Vec<sarc::Entry> = sarc::parse(&dress_figure_pack(&pack_named(name, TOKEN_INFO), name, b.tag, &p, &TOKEN_WEAR).unwrap()).unwrap();
        let ac: Byml = Byml::parse(&sarc::get(&out, &actor_file(name)).unwrap().data).unwrap();
        let c: &Node = ac.root.get("Components").unwrap();
        assert_eq!(c.get(MODEL_REF).and_then(|v| v.as_str()), Some(format!("?{}", info_file(name)).as_str()));
        assert_eq!(c.get(AS_REF).and_then(|v| v.as_str()), Some(TOKEN_AS));
        let kit: &str = "Obj_OOTRR_Soul_Gohma_GH";
        let kout: Vec<sarc::Entry> = sarc::parse(&dress_figure_pack(&pack_named(kit, TOKEN_INFO), kit, b.tag, &p, &TOKEN_WEAR).unwrap()).unwrap();
        let kac: Byml = Byml::parse(&sarc::get(&kout, &actor_file(kit)).unwrap().data).unwrap();
        assert_eq!(kac.root.get("Components").and_then(|x| x.get(AS_REF)).and_then(|v| v.as_str()), Some(KIT_AS));
        let an: Byml = Byml::parse(&sarc::get(&out, ANIMS).unwrap().data).unwrap();
        let names: Vec<String> = projects(an.root.get(ANIM_LIST));
        assert_eq!(names[0], ground_anim(b.tag));
        assert!(names.contains(&pose_copy(b)) && !names.iter().any(|x| x == COMMON_ANIM), "{names:?}");
        assert!(dress_figure_pack(&pack_named(name, "?Component/ModelInfo/Item_Dungeon_Compass.engine__component__ModelInfo.bgyml"), name, b.tag, &p, &TOKEN_WEAR).is_err());
        let info: Byml = Byml::parse(&sarc::get(&out, &info_file(name)).unwrap().data).unwrap();
        assert_eq!(info.root.get(PROJECT_ROW).and_then(Node::as_str), Some(p.project.as_str()));
        assert_eq!(info.root.get("FmdbName").and_then(Node::as_str), Some(p.fmdb.as_str()));
        assert_eq!(info.root.get(VARIATIONS), Some(&p.variations));
        let k: f32 = p.scale().unwrap();
        assert_eq!(xyz(info.root.get(MODEL_SCALE)), Some([k; 3]), "the figure is small before any clip plays");
        let table: Vec<u8> = rf.zs.decompress(&rf.read(ACTOR_INFO).unwrap()).unwrap();
        let mut y: Byml = Byml::parse(&table).unwrap();
        let mut row: Node = y.root.as_arr().unwrap().iter().find(|x| rows::id(x) == Some(TOKEN)).cloned().unwrap();
        row.set("__RowId", Node::Str(name.to_string()));
        y.root.as_arr_mut().unwrap().push(row);
        let built: Byml = Byml::parse(&dress_figure_row(&y.write().unwrap(), name, b.tag, &p, &TOKEN_WEAR).unwrap()).unwrap();
        let r: &Node = built.root.as_arr().unwrap().iter().find(|x| rows::id(x) == Some(name)).unwrap();
        assert_eq!(r.get("FmdbName").and_then(Node::as_str), Some("Enemy_DungeonBoss_Gohma"));
        assert_eq!(xyz(r.get(MODEL_SCALE)), Some([k; 3]));
        let mx: [f32; 3] = xyz(r.get("ModelAabbMax")).unwrap();
        let mn: [f32; 3] = xyz(r.get("ModelAabbMin")).unwrap();
        let big: f32 = (0..3).map(|i| mx[i] - mn[i]).fold(0.0, f32::max);
        assert!((big - FIGURE_SIZE).abs() < 1e-4, "{big}");
        let ps: Vec<String> = projects(r.get(ANIM_LIST));
        assert!(ps.contains(&ground_anim(b.tag)) && ps.contains(&pose_copy(b)) && !ps.iter().any(|x| x == COMMON_ANIM), "{ps:?}");
        assert!(heap(r.get(HEAPS[0])).unwrap() >= p.heaps[0]);
    }

    #[test]
    fn a_ground_figure_has_its_lowest_point_where_a_heart_piece_has_it() {
        let Some(mut rf) = real() else { return };
        let t: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let heart: [f32; 3] = xyz(rows::find(&t, "Obj_Heart_Piece").unwrap().get("ModelAabbMin")).unwrap();
        let common: Vec<u8> = rf.read_zs(&pose_file(COMMON_ANIM)).unwrap();
        let spin: usize = root_bases(&common).unwrap().into_iter().find(|x| x.0 == "Rotate_Obj").unwrap().1;
        let y: f32 = f32_at(&common, spin + 32).unwrap();
        assert!((y - SPIN_Y).abs() < 1e-4, "{y}");
        assert!((y + heart[1] - HEART_BOTTOM).abs() < 0.005, "{}", y + heart[1]);
        let measured: [(&str, f32); 5] = [("Gohma", -0.146), ("Phantom", -0.159), ("Bongo", -0.062), ("Twinrova", -0.347), ("Ganon", -0.182)];
        for b in &BOSSES {
            let p: Pose = pose_of(&mut rf, b);
            let low: f32 = p.min[1] * p.scale().unwrap();
            let bottom: f32 = y + p.ground_lift().unwrap() + low;
            assert!((bottom - HEART_BOTTOM - b.below).abs() < 1e-4, "{} {bottom}", b.tag);
            let boxed: f32 = HEART_BOTTOM - SPIN_Y - low;
            let raised: f32 = p.ground_lift().unwrap() - boxed;
            match measured.iter().find(|m| m.0 == b.tag) {
                Some(m) => assert!((m.1 + raised - HEART_BOTTOM).abs() < 0.001, "{} {raised}", b.tag),
                None => assert!(raised.abs() < 1e-4, "{} {raised}", b.tag),
            }
        }
    }

    #[test]
    fn a_shelf_keeps_the_figure_spin_and_not_the_ground_one() {
        let row = |n: String| Node::Map(vec![(PROJECT_ROW.to_string(), Node::Str(n))]);
        let mut l: Vec<Node> = vec![row(ground_anim("Morpha")), row(POSES.to_string())];
        assert!(shelf_anims(&mut l));
        assert_eq!(projects(Some(&Node::Arr(l.clone()))), vec![figure_anim("Morpha"), POSES.to_string()]);
        assert!(!shelf_anims(&mut l));
    }
}
