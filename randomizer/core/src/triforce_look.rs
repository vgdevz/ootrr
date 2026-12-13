//! The Triforce piece: a mod-made item actor showing the artist's Triforce piece (mesh and maps
//! from `tools/triforce_piece.py`).
//!
//! The model is the gold Skulltula token's, which has the bones the token's hold-up animation
//! turns and a gold material with albedo, normal, roughness, metalness and occlusion maps: the
//! piece's mesh takes the place of the token's in its buffers ([`fill`]), and the material's maps
//! point at the piece's own textures ([`art`]). The model stays in the token's project under a
//! name of the same length, so the project's attached animation file still serves it.

use std::path::PathBuf as PB;

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::fres::fill::{self, Geo, Room, Vert};
use crate::fres::bin::{ptr_at, put32, u16_at, u32_at};
use crate::fres::{half, model};
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO, ROW_ID};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::{grow_out, Out};
use crate::zs;

pub mod art;
pub mod mesh;

pub const ACTOR: &str = "OOTRR_TriforcePiece";
pub const MAX_NAME: usize = 25;
pub const TEMPLATE: &str = "TBox_Rupee_Green";
pub const ANIM_ACTOR: &str = "Item_Token_Gold";
/// The pack holding the token model's own model info.
pub const HOST: &str = "Obj_Token_Gold";
pub const PROJECT: &str = "Obj_Token_Gold";
pub const SRC_FMDB: &str = "Obj_Token_Gold";
pub const FMDB: &str = "Obj_Triforce_P";
pub const SHAPE: &str = "Token_Gold__Mt_Obj_Token_Gold";
pub const ANIM_PARAM: &str = "Component/AnimationParam/Obj_Token_Gold.engine__component__AnimationParam.bgyml";
pub const POUCH_MSG: &str = "ActorMsg/PouchContent.msbt";
pub const NAME: &str = "Triforce Piece";
pub const GET_MESSAGE: &str = "You got a Triforce Piece!";
pub const CAPTION: &str = "Gather enough pieces to\ncomplete the Triforce.";

/// The piece's pickup: on the ground, dropped by a breakable, left by a Gold Skulltula (its kit
/// forms) or sold on a shop shelf. Like the dungeon items' and other players' pickups it is its own
/// item (crate::slice::key_spots::own_identity), never put in the pouch, so every copy plays its
/// get, where crate::triforce counts it. It is built from the Compass item, as a boss soul's pickup
/// is, wearing the piece's model.
pub const PACK: &str = "Obj_TriforcePiece";
pub const PICKUP_CONTENT: &str = "Item_Dungeon_Compass";

pub fn pick() -> crate::slice::key_spots::Pick {
    let args: Vec<String> = ["--name", PACK, "--model-from", ACTOR].iter().map(|s| s.to_string()).collect();
    crate::slice::key_spots::Pick { content: PICKUP_CONTENT.to_string(), pack: PACK.to_string(), args }
}

/// The pickup and its Gold Skulltula forms.
pub fn pickup_names() -> [String; 3] {
    let p = pick();
    [p.pack.clone(), p.kit(), p.hang()]
}

pub fn is_pickup(name: &str) -> bool {
    pickup_names().iter().any(|n| n == name)
}

pub fn by_pack(pack: &str) -> Option<crate::slice::key_spots::Pick> {
    (pack == PACK).then(pick)
}

/// The game's actor showing the model `shown` shows, at its size: the piece wears the gold
/// token's model, and the piece's own actor only exists once the mod is written.
pub fn shape(shown: &str) -> &str {
    if shown == ACTOR { HOST } else { shown }
}

/// How wide the piece is, in metres: the size the earlier piece had, close to the token's.
const WIDTH: f64 = 0.41;

pub fn src_model() -> String {
    format!("Model/{PROJECT}.{SRC_FMDB}.bfres.zs")
}

pub fn model_path() -> String {
    format!("Model/{PROJECT}.{FMDB}.bfres.zs")
}

pub fn pack_of(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

pub fn param_of(name: &str) -> String {
    format!("Actor/{name}.engine__actor__ActorParam.bgyml")
}

pub fn model_info_of(fmdb: &str) -> String {
    format!("Component/ModelInfo/{fmdb}.engine__component__ModelInfo.bgyml")
}

pub fn sources() -> Vec<String> {
    let mut v: Vec<String> = vec![src_model(), pack_of(TEMPLATE), pack_of(ANIM_ACTOR), pack_of(HOST)];
    v.extend(art::sources());
    v
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: V3) -> V3 {
    let n: f64 = dot(a, a).sqrt().max(1e-12);
    a.map(|x| x / n)
}

/// The FBX's point turned so the piece stands with its tip up and its front facing +Z: the FBX
/// tip points down X and the faces lie across Z.
fn stand(p: V3) -> V3 {
    [p[1], -p[0], p[2]]
}

/// The piece's mesh, flat shaded: each face gets its own corners, its normal and the texture
/// directions of its UVs. Centred on the origin and [`WIDTH`] wide. V counts down the maps, the
/// way the game's textures are stored.
pub fn piece() -> Geo {
    let pts: Vec<V3> = mesh::POINTS.iter().map(|p| stand(*p)).collect();
    let lo: V3 = [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).fold(f64::MAX, f64::min));
    let hi: V3 = [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).fold(f64::MIN, f64::max));
    let mid: V3 = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let s: f64 = WIDTH / (hi[0] - lo[0]);
    let at = |i: usize| -> V3 { [0, 1, 2].map(|k| (pts[i][k] - mid[k]) * s) };
    let mut g: Geo = Geo::default();
    for f in mesh::FACES {
        let c: Vec<(V3, [f64; 2])> = f.iter().map(|(i, u, v)| (at(*i), [*u, 1.0 - *v])).collect();
        // Newell's normal follows the winding, which the FBX keeps outward.
        let mut n: V3 = [0.0; 3];
        for k in 0..c.len() {
            n = [0, 1, 2].map(|j| n[j] + cross(c[k].0, c[(k + 1) % c.len()].0)[j]);
        }
        let n: V3 = unit(n);
        let (mut du, mut dv): (V3, V3) = ([0.0; 3], [0.0; 3]);
        for k in 1..c.len() - 1 {
            let (e1, e2): (V3, V3) = (sub(c[k].0, c[0].0), sub(c[k + 1].0, c[0].0));
            let (a, b): ([f64; 2], [f64; 2]) = ([c[k].1[0] - c[0].1[0], c[k].1[1] - c[0].1[1]], [c[k + 1].1[0] - c[0].1[0], c[k + 1].1[1] - c[0].1[1]]);
            let det: f64 = a[0] * b[1] - b[0] * a[1];
            if det.abs() > 1e-12 {
                du = [0, 1, 2].map(|j| du[j] + (e1[j] * b[1] - e2[j] * a[1]) / det.abs() * det.signum());
                dv = [0, 1, 2].map(|j| dv[j] + (e2[j] * a[0] - e1[j] * b[0]) / det.abs() * det.signum());
            }
        }
        let t: V3 = unit(sub(du, n.map(|x| x * dot(du, n))));
        // The game's tangents have the normal crossed with them point up the picture (-V).
        let sign: f64 = if dot(cross(n, t), dv) <= 0.0 { 1.0 } else { -1.0 };
        let first: usize = g.verts.len();
        g.verts.extend(c.iter().map(|(p, uv)| Vert { at: *p, up: n, uv: *uv, side: Some((t, sign)) }));
        for k in 1..c.len() - 1 {
            g.tris.push([first, first + k, first + k + 1]);
        }
    }
    g
}

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub min: V3,
    pub max: V3,
}

/// Swaps the one length-prefixed string `old` for `new` (the same length). Several of the token's
/// names contain its model name, so only whole names are matched.
fn rename_name(d: &mut [u8], old: &str, new: &str) -> Res<()> {
    if old.len() != new.len() {
        return Err(E::Msg(format!("triforce piece: {new} must be as long as {old}")));
    }
    let mut want: Vec<u8> = (old.len() as u16).to_le_bytes().to_vec();
    want.extend_from_slice(old.as_bytes());
    want.push(0);
    let hits: Vec<usize> = d.windows(want.len()).enumerate().filter(|(_, w)| *w == want.as_slice()).map(|(i, _)| i).collect();
    if hits.len() != 1 {
        return Err(E::Msg(format!("triforce piece: the token model names {old} {} times, not once", hits.len())));
    }
    d[hits[0] + 2..hits[0] + 2 + new.len()].copy_from_slice(new.as_bytes());
    Ok(())
}

/// Where the file's model name tree sits (pointer at 0x30 of the BFRES header).
const MODEL_DICT: usize = 0x30;

/// Bit `n` of `key` as the game's name trees count it: from the last character, lowest bit first.
fn key_bit(key: &[u8], n: u32) -> u8 {
    let i: usize = (n >> 3) as usize;
    if i >= key.len() { 0 } else { (key[key.len() - 1 - i] >> (n & 7)) & 1 }
}

/// Node `k` of the name tree at `at`: the bit it tests, its two children and its key.
fn tree_node(d: &[u8], at: usize, k: usize) -> Res<(i32, usize, usize, Vec<u8>)> {
    let o: usize = at + 8 + 16 * k;
    let kp: usize = ptr_at(d, o + 8)?;
    let len: usize = usize::from(u16_at(d, kp)?);
    let key: Vec<u8> = d.get(kp + 2..kp + 2 + len).ok_or(E::Format("triforce piece: a model name leaves the file"))?.to_vec();
    Ok((u32_at(d, o)? as i32, usize::from(u16_at(d, o + 4)?), usize::from(u16_at(d, o + 6)?), key))
}

/// Whether the name tree at `at` leads to every one of its keys, walked the way the game looks a
/// name up.
fn tree_resolves(d: &[u8], at: usize) -> Res<bool> {
    let n: usize = u32_at(d, at + 4)? as usize;
    for i in 1..=n {
        let key: Vec<u8> = tree_node(d, at, i)?.3;
        let mut prev = tree_node(d, at, 0)?;
        let mut ci: usize = prev.1;
        let mut child = tree_node(d, at, ci)?;
        let mut steps: usize = 0;
        while prev.0 < child.0 && steps <= n {
            ci = if key_bit(&key, child.0 as u32) == 1 { child.2 } else { child.1 };
            prev = child;
            child = tree_node(d, at, ci)?;
            steps += 1;
        }
        if ci != i || child.3 != key {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The game finds a model in its file by name, through a tree that tests bits of the name. The
/// token file holds one model, so its tree has one entry, which tests the lowest set bit of the
/// name counted from its last character: the token's name ends in `d` (bit 2), the piece's in
/// `P` (bit 4). Left as it was, the tree no longer leads to the renamed model, the game cannot
/// load it, the piece is never made, and a chest holding one never opens.
fn retree(d: &mut [u8]) -> Res<()> {
    let at: usize = ptr_at(d, MODEL_DICT)?;
    if u32_at(d, at + 4)? != 1 {
        return Err(E::Format("triforce piece: the token file no longer holds one model, the game files differ"));
    }
    let (root_bit, root_left, root_right, _) = tree_node(d, at, 0)?;
    let (_, left, right, key) = tree_node(d, at, 1)?;
    if (root_bit, root_left, root_right, left, right) != (-1, 1, 0, 0, 1) || key != FMDB.as_bytes() {
        return Err(E::Format("triforce piece: the token's model name tree is not the one-entry tree it was, the game files differ"));
    }
    let bit: u32 = (0..8 * key.len() as u32).find(|n| key_bit(&key, *n) == 1).ok_or(E::Format("triforce piece: the model name has no set bit"))?;
    put32(d, at + 8 + 16, bit)?;
    if !tree_resolves(d, at)? {
        return Err(E::Format("triforce piece: the model name tree does not lead to the piece's model"));
    }
    Ok(())
}

/// The token model `src` (decompressed) turned into the piece's.
pub fn build_model(src: &[u8]) -> Res<(Vec<u8>, Info)> {
    let mut d: Vec<u8> = src.to_vec();
    if !d.windows(19).any(|w| w == b"LoadAttachAnim.flag") {
        return Err(E::Format("triforce piece: the token model no longer loads its project's animation, the game files differ"));
    }
    rename_name(&mut d, SRC_FMDB, FMDB)?;
    rename_name(&mut d, &format!("{PROJECT}.{SRC_FMDB}"), &format!("{PROJECT}.{FMDB}"))?;
    retree(&mut d)?;
    for (sfx, _) in art::MAPS {
        rename_name(&mut d, &art::old_name(sfx), &art::new_name(sfx))?;
    }
    let g: Geo = piece();
    let rooms: Vec<Room> = fill::rooms(&d, SHAPE)?;
    if rooms.iter().any(|r| !g.fits(*r)) {
        return Err(E::Format("triforce piece: the mesh does not fit the token's detail levels"));
    }
    fill::fill(&mut d, SHAPE, &vec![g.clone(); rooms.len()])?;
    let m: model::Model = model::read(&d)?;
    if m.shapes.len() != 1 || m.bones.get(m.rigid.first().copied().unwrap_or(usize::MAX)).is_none() {
        return Err(E::Format("triforce piece: the token model has another shape or no rigid bone"));
    }
    let mut lo: V3 = [f64::MAX; 3];
    let mut hi: V3 = [f64::MIN; 3];
    for v in &g.verts {
        for k in 0..3 {
            let x: f64 = half::to_f32(half::from_f32(v.at[k] as f32)) as f64;
            lo[k] = lo[k].min(x);
            hi[k] = hi[k].max(x);
        }
    }
    Ok((d, Info { min: lo, max: hi }))
}

fn byml_entry(es: &[Entry], name: &str, pack: &str) -> Res<Byml> {
    Byml::parse(&sarc::get(es, name).ok_or_else(|| E::Msg(format!("{pack} has no {name}")))?.data)
}

pub fn build_pack(rf: &mut Romfs) -> Res<Vec<Entry>> {
    let tp: String = pack_of(TEMPLATE);
    let template: Vec<Entry> = sarc::parse(&rf.read_zs(&tp)?)?;
    let token: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(ANIM_ACTOR))?)?;
    let host: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(HOST))?)?;
    let mut param: Byml = byml_entry(&template, &param_of(TEMPLATE), &tp)?;
    let comps: &mut Node = param.root.get_mut("Components").ok_or_else(|| E::Msg(format!("{TEMPLATE} has no Components")))?;
    let old_model: String = comps.get("ModelInfoRef").and_then(|v| v.as_str()).map(|s| s.trim_start_matches('?').to_string()).ok_or_else(|| E::Msg(format!("{TEMPLATE} has no ModelInfoRef")))?;
    let old_anim: String = comps.get("AnimationRef").and_then(|v| v.as_str()).map(|s| s.trim_start_matches('?').to_string()).ok_or_else(|| E::Msg(format!("{TEMPLATE} has no AnimationRef")))?;
    if comps.get("ASRef").and_then(|v| v.as_str()) != Some("?AS/Item_Common.root.asb") {
        return Err(E::Msg(format!("{TEMPLATE} no longer plays the Item_Common hold-up animation set")));
    }
    comps.set("ModelInfoRef", Node::Str(format!("?{}", model_info_of(FMDB))));
    comps.set("AnimationRef", Node::Str(format!("?{ANIM_PARAM}")));
    comps.set("ActorNameRef", Node::Str(crate::pickup_pack::actor::own_name_ref(ACTOR)));
    let mut info: Byml = byml_entry(&host, &model_info_of(SRC_FMDB), &pack_of(HOST))?;
    if info.root.get("FmdbName").and_then(|v| v.as_str()) != Some(SRC_FMDB) || info.root.get("ModelProjectName").and_then(|v| v.as_str()) != Some(PROJECT) {
        return Err(E::Msg(format!("{HOST}'s model info does not name {PROJECT}.{SRC_FMDB}")));
    }
    info.root.set("FmdbName", Node::Str(FMDB.to_string()));
    info.root.set("ModelProjectName", Node::Str(PROJECT.to_string()));
    let anim: &Entry = sarc::get(&token, ANIM_PARAM).ok_or_else(|| E::Msg(format!("{ANIM_ACTOR} has no {ANIM_PARAM}")))?;
    let mut out: Vec<Entry> = template.iter().filter(|e| e.name != param_of(TEMPLATE) && e.name != old_model && e.name != old_anim).cloned().collect();
    out.push(Entry { name: param_of(ACTOR), data: param.write()? });
    out.push(Entry { name: model_info_of(FMDB), data: info.write()? });
    out.push(Entry { name: ANIM_PARAM.to_string(), data: anim.data.clone() });
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn aabb(v: V3) -> Node {
    Node::Map(vec![("X".to_string(), Node::F32(v[0] as f32)), ("Y".to_string(), Node::F32(v[1] as f32)), ("Z".to_string(), Node::F32(v[2] as f32))])
}

fn int(n: &Node, k: &str) -> i32 {
    match n.get(k) {
        Some(Node::I32(x)) => *x,
        Some(Node::U32(x)) => *x as i32,
        _ => 0,
    }
}

pub fn actor_rows(info: &mut Byml, game: &mut Byml, m: &Info, grow: usize) -> Res<()> {
    let base: Node = rows::need(info, TEMPLATE, ACTOR_INFO)?.clone();
    let tok: Node = rows::need(info, ANIM_ACTOR, ACTOR_INFO)?.clone();
    let mut a: Node = base.clone();
    a.remove("ModelVariationFmabName");
    a.set(ROW_ID, Node::Str(ACTOR.to_string()));
    a.set("ActorName", Node::Str(ACTOR.to_string()));
    a.set("ModelProjectName", Node::Str(PROJECT.to_string()));
    a.set("FmdbName", Node::Str(FMDB.to_string()));
    a.set("ModelAabbMin", aabb(m.min));
    a.set("ModelAabbMax", aabb(m.max));
    a.set("AnimationResources", tok.get("AnimationResources").cloned().ok_or_else(|| E::Msg(format!("{ANIM_ACTOR} has no AnimationResources")))?);
    let heap: i32 = int(&base, rows::HEAP).max(int(&tok, rows::HEAP)) + i32::try_from(grow).map_err(|_| E::Format("triforce piece: the pack grew too much"))?;
    a.set(rows::HEAP, Node::I32((heap + 7) / 8 * 8));
    a.set("PreActorRenderInfoHeapSize", Node::I32(int(&base, "PreActorRenderInfoHeapSize").max(int(&tok, "PreActorRenderInfoHeapSize"))));
    let mut g: Node = rows::need(game, ANIM_ACTOR, GAME_ACTOR_INFO)?.clone();
    g.set(ROW_ID, Node::Str(ACTOR.to_string()));
    let i: usize = rows::insert(info, a)?;
    let j: usize = rows::insert(game, g)?;
    if i != j {
        return Err(E::Msg(format!("triforce piece: {ACTOR} sits at {i} in the actor table and at {j} in the game actor table")));
    }
    Ok(())
}

pub fn pouch_row(pouch: &mut Byml) -> Res<()> {
    let r: Node = rows::pouch_row(rows::need(pouch, TEMPLATE, POUCH_INFO)?, ACTOR);
    rows::insert(pouch, r)?;
    Ok(())
}

pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &Entry = sarc::get(&es, POUCH_MSG).ok_or_else(|| E::Msg(format!("a language archive has no {POUCH_MSG}")))?;
    let mut m: crate::msbt::Msbt = crate::msbt::parse(&e.data)?;
    m.put_markup(&format!("{ACTOR}_Name"), NAME)?;
    m.put_markup(&format!("{ACTOR}_GetMessage"), GET_MESSAGE)?;
    m.put_markup(&format!("{ACTOR}_GetCaption"), CAPTION)?;
    m.put_markup(&format!("{ACTOR}_Caption"), CAPTION)?;
    for n in pickup_names() {
        m.put_markup(&format!("{n}_Name"), NAME)?;
        m.put_markup(&format!("{n}_GetMessage"), GET_MESSAGE)?;
        m.put_markup(&format!("{n}_GetCaption"), CAPTION)?;
        m.put_markup(&format!("{n}_Caption"), CAPTION)?;
    }
    sarc::set(&mut es, POUCH_MSG, m.write()?);
    sarc::write(&es)
}

#[derive(Debug, Default)]
pub struct Made {
    pub outs: Vec<Out>,
    pub sizes: Vec<(String, u32)>,
}

fn current(rf: &mut Romfs, root: &PB, p: &str) -> Res<(Vec<u8>, Option<u32>)> {
    let f: PB = p.split('/').fold(root.clone(), |a, s| a.join(s));
    let z: Vec<u8> = match std::fs::read(&f) {
        Ok(b) => b,
        Err(_) => rf.read(p)?,
    };
    let id: Option<u32> = dict_id(&z);
    Ok((rf.zs.decompress(&z)?, id))
}

fn edited(rf: &mut Romfs, root: &PB, p: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<Out> {
    let (raw, id): (Vec<u8>, Option<u32>) = current(rf, root, p)?;
    let out: Vec<u8> = f(&raw)?;
    Ok(Out { path: p.to_string(), old: raw.len(), new: out.len(), z: zs::compress_raw(&out, id)? })
}

pub fn stage(rf: &mut Romfs, root: &PB, rst: &Rst) -> Res<Made> {
    if ACTOR.len() > MAX_NAME {
        return Err(E::Msg(format!("{ACTOR}: display names over {MAX_NAME} characters are not created")));
    }
    if rf.has(&pack_of(ACTOR))? {
        return Err(E::Msg(format!("the game already ships {ACTOR}")));
    }
    let mut m: Made = Made::default();
    let src_z: Vec<u8> = rf.read(&src_model())?;
    let src: Vec<u8> = rf.zs.decompress(&src_z)?;
    let (model, info): (Vec<u8>, Info) = build_model(&src)?;
    let mp: String = model_path();
    let model_size: u32 = rst.get(&src_model()).ok_or_else(|| E::Msg(format!("{} has no size table entry", src_model())))?;
    m.sizes.push((mp.clone(), model_size.max(model.len() as u32)));
    m.outs.push(Out { path: mp, old: 0, new: model.len(), z: zs::compress_raw(&model, dict_id(&src_z))? });
    for (sfx, _) in art::MAPS {
        let from: String = art::tex_file(&art::old_name(sfx));
        let tz: Vec<u8> = rf.read(&from)?;
        let tex: Vec<u8> = art::texture(&rf.zs.decompress(&tz)?, sfx)?;
        let size: u32 = rst.get(&from).ok_or_else(|| E::Msg(format!("{from} has no size table entry")))?;
        let to: String = art::tex_file(&art::new_name(sfx));
        m.sizes.push((to.clone(), size.max(tex.len() as u32)));
        m.outs.push(Out { path: to, old: 0, new: tex.len(), z: zs::compress_raw(&tex, dict_id(&tz))? });
    }
    let es: Vec<Entry> = build_pack(rf)?;
    let template_raw: Vec<u8> = rf.read_zs(&pack_of(TEMPLATE))?;
    let near: Vec<(String, usize)> = sarc::parse(&template_raw)?.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let raw: Vec<u8> = sarc::write(&es)?;
    for e in es.iter().filter(|e| e.name.contains(ACTOR) || e.name.contains(FMDB)) {
        m.sizes.push((e.name.clone(), file_size(rst, &near, &e.name, e.data.len())?));
    }
    let pp: String = pack_of(ACTOR);
    m.sizes.push((pp.clone(), pack_size(raw.len())?));
    let pid: Option<u32> = dict_id(&rf.read(&pack_of(TEMPLATE))?);
    m.outs.push(Out { path: pp, old: 0, new: raw.len(), z: zs::compress_raw(&raw, pid)? });
    let grow: usize = raw.len().saturating_sub(template_raw.len());
    let (iraw, iid): (Vec<u8>, Option<u32>) = current(rf, root, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, Option<u32>) = current(rf, root, GAME_ACTOR_INFO)?;
    let mut ai: Byml = Byml::parse(&iraw)?;
    let mut gi: Byml = Byml::parse(&graw)?;
    actor_rows(&mut ai, &mut gi, &info, grow)?;
    for (p, y, old, id) in [(ACTOR_INFO, &ai, iraw.len(), iid), (GAME_ACTOR_INFO, &gi, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), old, new: out.len(), z: zs::compress_raw(&out, id)? });
    }
    m.outs.push(edited(rf, root, POUCH_INFO, |raw: &[u8]| {
        let mut y: Byml = Byml::parse(raw)?;
        pouch_row(&mut y)?;
        y.write()
    })?);
    for l in crate::hints::languages(rf)? {
        m.outs.push(edited(rf, root, &l, text_file)?);
    }
    Ok(m)
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, on: bool) -> Res<usize> {
    if !on {
        return Ok(0);
    }
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("triforce piece: no size table"))?;
    let root: PB = pk.work.join("romfs");
    let m: Made = stage(rf, &root, t)?;
    for o in &m.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    for (p, sz) in &m.sizes {
        t.set_size(p, *sz)?;
    }
    for o in m.outs.iter().filter(|o| !m.sizes.iter().any(|s| s.0 == o.path)) {
        grow_out(rf, t, o)?;
    }
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_piece_is_a_closed_outward_faced_triangle_of_item_size_standing_on_its_tip_axis() {
        let g: Geo = piece();
        assert_eq!((g.verts.len(), g.tris.len()), (72, 32));
        let lo: V3 = [0, 1, 2].map(|k| g.verts.iter().map(|v| v.at[k]).fold(f64::MAX, f64::min));
        let hi: V3 = [0, 1, 2].map(|k| g.verts.iter().map(|v| v.at[k]).fold(f64::MIN, f64::max));
        let size: V3 = sub(hi, lo);
        assert!((size[0] - WIDTH).abs() < 1e-9 && size[1] > 0.3 && size[1] < 0.4 && size[2] > 0.02 && size[2] < 0.05, "{size:?}");
        assert!((0..3).all(|k| (hi[k] + lo[k]).abs() < 1e-9));
        // The tip is the highest point, in the middle.
        let top: &Vert = g.verts.iter().max_by(|a, b| a.at[1].total_cmp(&b.at[1])).unwrap();
        assert!(top.at[0].abs() < 0.01);
        // Every face points away from the middle, its winding agrees with its normal, and its
        // tangent lies along it, towards growing U.
        for t in &g.tris {
            let [a, b, c]: [&Vert; 3] = t.map(|i| &g.verts[i]);
            let n: V3 = cross(sub(b.at, a.at), sub(c.at, a.at));
            assert!(dot(n, a.up) > 0.0);
            let mid: V3 = [0, 1, 2].map(|k| (a.at[k] + b.at[k] + c.at[k]) / 3.0);
            assert!(dot(mid, a.up) > 0.0);
            let (s, sign): (V3, f64) = a.side.unwrap();
            assert!(dot(s, a.up).abs() < 1e-6 && sign.abs() == 1.0);
        }
        // The front and back are the two big flat faces.
        assert_eq!(g.verts.iter().filter(|v| v.up[2] > 0.999).count(), 3);
        assert_eq!(g.verts.iter().filter(|v| v.up[2] < -0.999).count(), 3);
        // Every edge is shared by two triangles: a closed solid.
        let key = |p: V3| p.map(|x| (x * 1e5).round() as i64);
        let mut edges: std::collections::BTreeMap<([i64; 3], [i64; 3]), i32> = std::collections::BTreeMap::new();
        for t in &g.tris {
            for k in 0..3 {
                let (a, b) = (key(g.verts[t[k]].at), key(g.verts[t[(k + 1) % 3]].at));
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|n| *n == 2), "open edges");
    }

    #[test]
    fn the_piece_model_is_the_token_s_with_the_piece_s_mesh_and_texture_names() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let src: Vec<u8> = rf.read_zs(&src_model()).unwrap();
        let (d, info): (Vec<u8>, Info) = build_model(&src).unwrap();
        assert_eq!(d.len(), src.len());
        crate::fres::merge::check(&d).unwrap();
        let m: model::Model = model::read(&d).unwrap();
        assert_eq!(m.shapes[0].name, SHAPE);
        assert!(m.bones.iter().any(|b| b.name == "Root"), "the hold-up animation turns the bone Root");
        for (sfx, _) in art::MAPS {
            assert!(d.windows(art::new_name(sfx).len()).any(|w| w == art::new_name(sfx).as_bytes()));
            assert!(!d.windows(art::old_name(sfx).len()).any(|w| w == art::old_name(sfx).as_bytes()));
        }
        assert!(d.windows(FMDB.len()).any(|w| w == FMDB.as_bytes()));
        // The game finds the model by name: the token's tree leads to the token, the piece's to
        // the piece, and a rename alone would leave the piece unfindable.
        assert!(tree_resolves(&src, ptr_at(&src, MODEL_DICT).unwrap()).unwrap());
        assert!(tree_resolves(&d, ptr_at(&d, MODEL_DICT).unwrap()).unwrap());
        assert_eq!(tree_node(&d, ptr_at(&d, MODEL_DICT).unwrap(), 1).unwrap().3, FMDB.as_bytes());
        let mut stale: Vec<u8> = src.clone();
        rename_name(&mut stale, SRC_FMDB, FMDB).unwrap();
        assert!(!tree_resolves(&stale, ptr_at(&stale, MODEL_DICT).unwrap()).unwrap(), "renaming alone already leads to the piece");
        let sheen: &[u8] = b"CmnTex_Chara_Fake_Specular_Obj_Rupee_Metal_Emc";
        assert!(d.windows(sheen.len()).any(|w| w == sheen), "the shared metal sheen stays");
        let size: V3 = sub(info.max, info.min);
        assert!((size[0] - WIDTH).abs() < 2e-3 && size[2] < 0.05, "{size:?}");
        for r in fill::rooms(&d, SHAPE).unwrap() {
            assert!(piece().fits(r));
        }
    }

    #[test]
    fn the_pack_swaps_the_rupee_model_for_the_piece_and_keeps_the_hold_up_set() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<Entry> = build_pack(&mut rf).unwrap();
        let names: Vec<&str> = es.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&param_of(ACTOR).as_str()) && names.contains(&model_info_of(FMDB).as_str()) && names.contains(&ANIM_PARAM));
        assert!(!names.contains(&param_of(TEMPLATE).as_str()));
        assert!(!names.iter().any(|n| n.contains("Obj_Rupee_Green.engine__component__ModelInfo")));
        let p: Byml = byml_entry(&es, &param_of(ACTOR), "piece").unwrap();
        let c: &Node = p.root.get("Components").unwrap();
        assert_eq!(c.get("ModelInfoRef").and_then(|v| v.as_str()), Some(format!("?{}", model_info_of(FMDB)).as_str()));
        assert_eq!(c.get("ASRef").and_then(|v| v.as_str()), Some("?AS/Item_Common.root.asb"));
        let mi: Byml = byml_entry(&es, &model_info_of(FMDB), "piece").unwrap();
        assert_eq!(mi.root.get("FmdbName").and_then(|v| v.as_str()), Some(FMDB));
        assert_eq!(mi.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(PROJECT));
    }

    #[test]
    fn staging_ships_the_model_and_five_textures_with_size_table_entries() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &PB::from("no_such_work_dir"), &rst).unwrap();
        let mut want: Vec<String> = vec![model_path(), pack_of(ACTOR)];
        want.extend(art::MAPS.iter().map(|(s, _)| art::tex_file(&art::new_name(s))));
        for p in &want {
            assert!(m.outs.iter().any(|o| &o.path == p), "{p} not shipped");
            assert!(m.sizes.iter().any(|s| &s.0 == p), "{p} has no size");
        }
        assert!(!rf.has(&model_path()).unwrap(), "the game has its own {}", model_path());
    }

    #[test]
    fn the_rows_and_text_land_in_the_real_tables() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let src: Vec<u8> = rf.read_zs(&src_model()).unwrap();
        let (_, info): (Vec<u8>, Info) = build_model(&src).unwrap();
        let mut ai: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let mut gi: Byml = rf.read_byml(GAME_ACTOR_INFO).unwrap();
        let mut pi: Byml = rf.read_byml(POUCH_INFO).unwrap();
        actor_rows(&mut ai, &mut gi, &info, 1000).unwrap();
        pouch_row(&mut pi).unwrap();
        let a: &Node = rows::find(&ai, ACTOR).unwrap();
        assert_eq!(a.get("FmdbName").and_then(|v| v.as_str()), Some(FMDB));
        assert_eq!(a.get("ActorName").and_then(|v| v.as_str()), Some(ACTOR));
        assert!(a.get("ModelVariationFmabName").is_none());
        assert!(rows::find(&gi, ACTOR).is_some());
        assert!(rows::find(&pi, ACTOR).is_some());
        assert!(rows::sorted(&ai).unwrap() && rows::sorted(&gi).unwrap());
        let lang: String = crate::hints::languages(&rf).unwrap().into_iter().find(|l| l.contains("USen")).unwrap();
        let t: Vec<u8> = text_file(&rf.read_zs(&lang).unwrap()).unwrap();
        let es: Vec<Entry> = sarc::parse(&t).unwrap();
        let msg: crate::msbt::Msbt = crate::msbt::parse(&sarc::get(&es, POUCH_MSG).unwrap().data).unwrap();
        for sfx in ["_Name", "_GetMessage", "_GetCaption", "_Caption"] {
            assert!(msg.find(&format!("{ACTOR}{sfx}")).is_some(), "{sfx}");
        }
    }
}
