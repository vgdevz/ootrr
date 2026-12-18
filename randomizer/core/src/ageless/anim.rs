use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::ageless::Opts;
use crate::error::{Error as E, Res};
use crate::fres::bin::{align, f32_at, name, ptr_at, put, put16, put32, put64, put_f32, u16_at, u32_at, u64_at};
use crate::fres::dict::{self, Node as DictNode};
use crate::fres::rlt::{self, Section};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const CHILD_AGELESS_NAME: &str = "Player_Child_Ageless_Animation";
pub const CHILD_AGELESS_02_NAME: &str = "Player_Child_Ageless_02_Animation";
pub const ADULT_AGELESS_NAME: &str = "Player_Adult_Ageless_Animation";
pub const CHILD_AGELESS_PATH: &str = "Model/Player_Child_Ageless_Animation.anim.bfres.zs";
pub const CHILD_AGELESS_02_PATH: &str = "Model/Player_Child_Ageless_02_Animation.anim.bfres.zs";
pub const ADULT_AGELESS_PATH: &str = "Model/Player_Adult_Ageless_Animation.anim.bfres.zs";

const CHILD_MODEL: &str = "Model/Player_Child.Player_Child.bfres.zs";
const ADULT_MODEL: &str = "Model/Player_Adult.Player_Adult.bfres.zs";
const ANIM_DICT: u32 = 1;
const HEADER: usize = 0xf0;
const FSKA_SIZE: usize = 0x50;
const BONE_ANIM_SIZE: usize = 0x38;
const CURVE_SIZE: usize = 0x30;
const EXT_FLAG: &str = "LoadAnimEventSet.flag";

const CHILD_FILES: [&str; 5] = [
    "Model/Player_Child_01_Animation.anim.bfres.zs",
    "Model/Player_Child_02_Animation.anim.bfres.zs",
    "Model/Player_Child_03_Animation.anim.bfres.zs",
    "Model/Player_Child_04_Animation.anim.bfres.zs",
    "Model/Player_Child_Cba_Animation.anim.bfres.zs",
];

const ADULT_FILES: [&str; 6] = [
    "Model/Player_Adult_01_Animation.anim.bfres.zs",
    "Model/Player_Adult_02_Animation.anim.bfres.zs",
    "Model/Player_Adult_02_H_Animation.anim.bfres.zs",
    "Model/Player_Adult_03_Animation.anim.bfres.zs",
    "Model/Player_Adult_04_Animation.anim.bfres.zs",
    "Model/Player_Adult_Cba_Animation.anim.bfres.zs",
];

pub fn size_peer(path: &str) -> Option<String> {
    if path == CHILD_AGELESS_PATH || path == CHILD_AGELESS_02_PATH {
        return Some(ADULT_FILES[5].to_string());
    }
    if path == ADULT_AGELESS_PATH {
        return Some(CHILD_FILES[0].to_string());
    }
    None
}

pub fn skeleton_bones(b: &[u8]) -> Res<BM<String, [f32; 3]>> {
    let fmdl: usize = ptr_at(b, 0x28)?;
    let sk: usize = ptr_at(b, fmdl + 0x18)?;
    if b.get(sk..sk + 4) != Some(b"FSKL".as_slice()) {
        return Err(E::Format("ageless anim: model has no FSKL"));
    }
    let arr: usize = ptr_at(b, sk + 0x10)?;
    let n: usize = u16_at(b, sk + 0x38)? as usize;
    let mut out: BM<String, [f32; 3]> = BM::new();
    for i in 0..n {
        let a: usize = arr + 0x58 * i;
        let bn: String = name(b, ptr_at(b, a)?)?;
        let t: [f32; 3] = [f32_at(b, a + 0x4c)?, f32_at(b, a + 0x50)?, f32_at(b, a + 0x54)?];
        out.insert(bn, t);
    }
    if let Some(&wl) = out.get("Weapon_L") {
        out.insert("Weapon_R".to_string(), [-wl[0], wl[1], -wl[2]]);
    }
    Ok(out)
}

fn clip_names(b: &[u8], out: &mut BS<String>) -> Res<()> {
    let arr: usize = ptr_at(b, 0x58)?;
    let cnt: usize = u16_at(b, 0xe2)? as usize;
    for i in 0..cnt {
        let fo: usize = arr + i * FSKA_SIZE;
        out.insert(name(b, ptr_at(b, fo + 0x08)?)?);
    }
    Ok(())
}

struct Clip {
    name: String,
    head: [u8; FSKA_SIZE],
    old_lo: usize,
    payload: Vec<u8>,
    bone_names: Vec<String>,
}

fn extract_clips(b: &[u8], skip: &BS<String>, seen: &mut BS<String>, want: impl Fn(&str) -> bool, out: &mut Vec<Clip>) -> Res<()> {
    let arr: usize = ptr_at(b, 0x58)?;
    let cnt: usize = u16_at(b, 0xe2)? as usize;
    let str_pool: usize = ptr_at(b, 0xd0)?;
    let str_head: usize = str_pool.checked_sub(0x14).ok_or(E::Format("ageless anim: bad string pool"))?;
    let mut order: Vec<(usize, usize)> = Vec::with_capacity(cnt);
    for i in 0..cnt {
        let fo: usize = arr + i * FSKA_SIZE;
        let bind: usize = ptr_at(b, fo + 0x20)?;
        order.push((bind, i));
    }
    order.sort_unstable();
    for k in 0..cnt {
        let (lo, i): (usize, usize) = order[k];
        let hi: usize = if k + 1 < cnt { order[k + 1].0 } else { str_head };
        if hi < lo || hi > b.len() {
            return Err(E::Format("ageless anim: invalid clip span"));
        }
        let fo: usize = arr + i * FSKA_SIZE;
        let cn: String = name(b, ptr_at(b, fo + 0x08)?)?;
        if skip.contains(&cn) || !want(&cn) || !seen.insert(cn.clone()) {
            continue;
        }
        let mut head: [u8; FSKA_SIZE] = [0; FSKA_SIZE];
        head.copy_from_slice(&b[fo..fo + FSKA_SIZE]);
        let ba: usize = ptr_at(b, fo + 0x28)?;
        let bcnt: usize = u16_at(b, fo + 0x4c)? as usize;
        let mut bone_names: Vec<String> = Vec::with_capacity(bcnt);
        for bi in 0..bcnt {
            let bo: usize = ba + bi * BONE_ANIM_SIZE;
            bone_names.push(name(b, ptr_at(b, bo)?)?);
        }
        out.push(Clip { name: cn, head, old_lo: lo, payload: b[lo..hi].to_vec(), bone_names });
    }
    Ok(())
}

struct StrPool {
    buf: Vec<u8>,
    map: BM<String, usize>,
    count: u32,
}

impl StrPool {
    fn new() -> StrPool {
        StrPool { buf: vec![0, 0, 0, 0], map: BM::new(), count: 0 }
    }

    fn intern(&mut self, s: &str) -> usize {
        if s.is_empty() {
            return 0;
        }
        if let Some(&o) = self.map.get(s) {
            return o;
        }
        let o: usize = self.buf.len();
        self.buf.extend_from_slice(&(s.len() as u16).to_le_bytes());
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
        if self.buf.len() % 2 != 0 {
            self.buf.push(0);
        }
        self.map.insert(s.to_string(), o);
        self.count += 1;
        o
    }
}

fn bone_shift(bone: &str, src: &BM<String, [f32; 3]>, dst: &BM<String, [f32; 3]>, ratio: f32) -> Option<[f32; 3]> {
    if let (Some(sr), Some(dr)) = (src.get(bone), dst.get(bone)) {
        return Some([dr[0] - sr[0] * ratio, dr[1] - sr[1] * ratio, dr[2] - sr[2] * ratio]);
    }
    if bone.starts_with("Ph_Pred_Ankle") {
        return Some([0.0, 0.0, 0.0]);
    }
    None
}

fn retarget_bone(out: &mut [u8], bo: usize, bone: &str, src: &BM<String, [f32; 3]>, dst: &BM<String, [f32; 3]>, ratio: f32) -> Res<()> {
    let Some(shift) = bone_shift(bone, src, dst, ratio) else {
        return Ok(());
    };
    let base: usize = ptr_at(out, bo + 0x10)?;
    let bbtrn: u8 = out[bo + 0x2f];
    if base != 0 && bbtrn == 7 {
        for c in 0..3 {
            let at: usize = base + (7 + c) * 4;
            let v: f32 = f32_at(out, at)?;
            put_f32(out, at, v * ratio + shift[c])?;
        }
    }
    let n_cur: usize = out[bo + 0x2e] as usize;
    let c_ptr: usize = ptr_at(out, bo + 0x08)?;
    if n_cur == 0 || c_ptr == 0 {
        return Ok(());
    }
    for ci in 0..n_cur {
        let co: usize = c_ptr + ci * CURVE_SIZE;
        let toff: u32 = u32_at(out, co + 0x14)?;
        let axis: usize = match toff {
            0x10 => 0,
            0x14 => 1,
            0x18 => 2,
            _ => continue,
        };
        let cf: u16 = u16_at(out, co + 0x10)?;
        let kt: u16 = (cf >> 2) & 3;
        if kt == 1 || kt == 2 {
            let d: f32 = f32_at(out, co + 0x20)?;
            let sc: f32 = f32_at(out, co + 0x24)?;
            let of: f32 = f32_at(out, co + 0x28)?;
            put_f32(out, co + 0x20, d * ratio)?;
            put_f32(out, co + 0x24, sc * ratio)?;
            put_f32(out, co + 0x28, of * ratio + shift[axis])?;
        } else if kt == 0 {
            let nk: usize = u16_at(out, co + 0x12)? as usize;
            let kp: usize = ptr_at(out, co + 0x08)?;
            for k in 0..nk {
                let va: usize = kp + (2 * k) * 4;
                let sa: usize = kp + (2 * k + 1) * 4;
                let v: f32 = f32_at(out, va)?;
                let sl: f32 = f32_at(out, sa)?;
                put_f32(out, va, v * ratio + shift[axis])?;
                put_f32(out, sa, sl * ratio)?;
            }
        }
    }
    Ok(())
}

fn write_dict(out: &mut Vec<u8>, names: &[&str], pool: &mut StrPool, str_refs: &mut Vec<(usize, usize)>, slots: &mut Vec<usize>) -> Res<usize> {
    let at: usize = align(out.len(), 8);
    let nodes: Vec<DictNode> = dict::build(names);
    out.resize(at + 8 + nodes.len() * 16, 0);
    put32(out, at + 4, names.len() as u32)?;
    for (i, n) in nodes.iter().enumerate() {
        let o: usize = at + 8 + i * 16;
        put32(out, o, n.bit)?;
        put16(out, o + 4, n.left)?;
        put16(out, o + 6, n.right)?;
        let so: usize = if i == 0 { 0 } else { pool.intern(names[i - 1]) };
        str_refs.push((o + 8, so));
        slots.push(o + 8);
    }
    Ok(at)
}

fn build_bfres(project: &str, clips: &[Clip], src: &BM<String, [f32; 3]>, dst: &BM<String, [f32; 3]>) -> Res<Vec<u8>> {
    let src_y: f32 = src.get("Skl_Root").ok_or(E::Format("ageless anim: source lacks Skl_Root"))?[1];
    let dst_y: f32 = dst.get("Skl_Root").ok_or(E::Format("ageless anim: target lacks Skl_Root"))?[1];
    let ratio: f32 = dst_y / src_y;

    let mut pool: StrPool = StrPool::new();
    let mut slots: Vec<usize> = Vec::new();
    let mut str_refs: Vec<(usize, usize)> = Vec::new();

    let n: usize = clips.len();
    let mut out: Vec<u8> = vec![0; HEADER + n * FSKA_SIZE];
    let ext_arr: usize = align(out.len(), 8);
    out.resize(ext_arr + 16, 0);

    let clip_name_refs: Vec<&str> = clips.iter().map(|c| c.name.as_str()).collect();
    let fska_dict: usize = write_dict(&mut out, &clip_name_refs, &mut pool, &mut str_refs, &mut slots)?;
    let ext_dict: usize = write_dict(&mut out, &[EXT_FLAG], &mut pool, &mut str_refs, &mut slots)?;

    for (i, c) in clips.iter().enumerate() {
        let fo: usize = HEADER + i * FSKA_SIZE;
        put(&mut out, fo, &c.head)?;
        let cn_off: usize = pool.intern(&c.name);
        str_refs.push((fo + 0x08, cn_off));
        slots.push(fo + 0x08);
        str_refs.push((fo + 0x10, 0));
        slots.push(fo + 0x10);

        let new_lo: usize = align(out.len(), 8);
        out.resize(new_lo, 0);
        out.extend_from_slice(&c.payload);
        let shift = |p: usize| -> Res<usize> {
            p.checked_sub(c.old_lo)
                .and_then(|d| new_lo.checked_add(d))
                .ok_or(E::Format("ageless anim: pointer out of clip bounds"))
        };
        let old_bind: usize = u64_at(&c.head, 0x20)? as usize;
        let old_ba: usize = u64_at(&c.head, 0x28)? as usize;
        let new_bind: usize = shift(old_bind)?;
        let new_ba: usize = shift(old_ba)?;
        put64(&mut out, fo + 0x20, new_bind as u64)?;
        put64(&mut out, fo + 0x28, new_ba as u64)?;
        slots.push(fo + 0x20);
        slots.push(fo + 0x28);

        let bcnt: usize = u16_at(&c.head, 0x4c)? as usize;
        for bi in 0..bcnt {
            let bo: usize = new_ba + bi * BONE_ANIM_SIZE;
            let bn: &str = &c.bone_names[bi];
            let b_off: usize = pool.intern(bn);
            str_refs.push((bo, b_off));
            slots.push(bo);

            let old_curves: usize = u64_at(&out, bo + 0x08)? as usize;
            if old_curves != 0 {
                let nc: usize = shift(old_curves)?;
                put64(&mut out, bo + 0x08, nc as u64)?;
                slots.push(bo + 0x08);
            }
            let old_base: usize = u64_at(&out, bo + 0x10)? as usize;
            if old_base != 0 {
                let nb: usize = shift(old_base)?;
                put64(&mut out, bo + 0x10, nb as u64)?;
                slots.push(bo + 0x10);
            }
            let n_cur: usize = out[bo + 0x2e] as usize;
            if n_cur > 0 && old_curves != 0 {
                let nc: usize = ptr_at(&out, bo + 0x08)?;
                for ci in 0..n_cur {
                    let co: usize = nc + ci * CURVE_SIZE;
                    let old_fp: usize = u64_at(&out, co)? as usize;
                    let old_kp: usize = u64_at(&out, co + 0x08)? as usize;
                    if old_fp != 0 {
                        put64(&mut out, co, shift(old_fp)? as u64)?;
                        slots.push(co);
                    }
                    if old_kp != 0 {
                        put64(&mut out, co + 0x08, shift(old_kp)? as u64)?;
                        slots.push(co + 0x08);
                    }
                }
            }
            retarget_bone(&mut out, bo, bn, src, dst, ratio)?;
        }
    }

    let file_name: String = format!("{project}.anim");
    let fn_off: usize = pool.intern(&file_name);

    let str_head: usize = align(out.len(), 4);
    out.resize(str_head + 0x14, 0);
    let pool_off: usize = str_head + 0x14;
    out.extend_from_slice(&pool.buf);
    let rlt_off: usize = align(out.len(), 8);
    out.resize(rlt_off, 0);

    put(&mut out, str_head, b"_STR")?;
    put32(&mut out, str_head + 0x08, (rlt_off - str_head) as u32)?;
    put32(&mut out, str_head + 0x10, pool.count)?;

    for (slot, rel) in str_refs {
        put64(&mut out, slot, (pool_off + rel) as u64)?;
    }

    let fn_ptr: usize = pool_off + fn_off;
    put(&mut out, 0x00, b"FRES    ")?;
    put32(&mut out, 0x08, 0x000a0400)?;
    put16(&mut out, 0x0c, 0xFEFF)?;
    out[0x0e] = 3;
    put32(&mut out, 0x10, (fn_ptr + 2) as u32)?;
    put16(&mut out, 0x16, 0)?;
    put64(&mut out, 0x20, fn_ptr as u64)?;
    put64(&mut out, 0x58, HEADER as u64)?;
    put64(&mut out, 0x60, fska_dict as u64)?;
    put64(&mut out, 0xb8, ext_arr as u64)?;
    put64(&mut out, 0xc0, ext_dict as u64)?;
    put64(&mut out, 0xd0, pool_off as u64)?;
    put32(&mut out, 0xd8, (rlt_off - pool_off) as u32)?;
    put16(&mut out, 0xe2, n as u16)?;
    put16(&mut out, 0xec, 1)?;
    slots.extend([0x20, 0x58, 0x60, 0xb8, 0xc0, 0xd0]);

    let secs: Vec<Section> = vec![
        Section { pos: 0, size: rlt_off, slots },
        Section { pos: rlt_off, size: 0, slots: Vec::new() },
        Section { pos: rlt_off, size: 0, slots: Vec::new() },
        Section { pos: rlt_off, size: 0, slots: Vec::new() },
        Section { pos: rlt_off, size: 0, slots: Vec::new() },
        Section { pos: rlt_off, size: 0, slots: Vec::new() },
    ];
    let tab: Vec<u8> = rlt::write(rlt_off, &secs)?;
    out.extend_from_slice(&tab);
    let total: usize = out.len();
    put32(&mut out, rlt::AT, rlt_off as u32)?;
    put32(&mut out, rlt::SIZE_AT, total as u32)?;
    Ok(out)
}

fn want_for_child(name: &str) -> bool {
    !name.contains("Horse") && !name.starts_with("Evt_")
}

fn want_for_adult(name: &str) -> bool {
    !name.starts_with("Tunnel_") && !name.starts_with("Evt_")
}

pub fn build_child_archives(rf: &mut Romfs) -> Res<(Vec<u8>, Vec<u8>)> {
    let src: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(ADULT_MODEL)?)?;
    let dst: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(CHILD_MODEL)?)?;
    let mut native: BS<String> = BS::new();
    for f in CHILD_FILES {
        clip_names(&rf.read_zs(f)?, &mut native)?;
    }
    let mut seen: BS<String> = BS::new();
    let mut clips: Vec<Clip> = Vec::new();
    for f in ADULT_FILES {
        let raw: Vec<u8> = rf.read_zs(f)?;
        extract_clips(&raw, &native, &mut seen, want_for_child, &mut clips)?;
    }
    let mid: usize = clips.len() / 2;
    let first: Vec<u8> = build_bfres(CHILD_AGELESS_NAME, &clips[..mid], &src, &dst)?;
    let second: Vec<u8> = build_bfres(CHILD_AGELESS_02_NAME, &clips[mid..], &src, &dst)?;
    Ok((first, second))
}

pub fn build_adult_archive(rf: &mut Romfs) -> Res<Vec<u8>> {
    let src: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(CHILD_MODEL)?)?;
    let dst: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(ADULT_MODEL)?)?;
    let mut native: BS<String> = BS::new();
    for f in ADULT_FILES {
        clip_names(&rf.read_zs(f)?, &mut native)?;
    }
    let mut seen: BS<String> = BS::new();
    let mut clips: Vec<Clip> = Vec::new();
    for f in CHILD_FILES {
        let raw: Vec<u8> = rf.read_zs(f)?;
        extract_clips(&raw, &native, &mut seen, want_for_adult, &mut clips)?;
    }
    build_bfres(ADULT_AGELESS_NAME, &clips, &src, &dst)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, o: &Opts) -> Res<()> {
    if o.child_needs_adult_anims() {
        let (first, second): (Vec<u8>, Vec<u8>) = build_child_archives(rf)?;
        let z1: Vec<u8> = zs::compress_raw(&first, Some(ANIM_DICT))?;
        let z2: Vec<u8> = zs::compress_raw(&second, Some(ANIM_DICT))?;
        late.push(Out { path: CHILD_AGELESS_PATH.to_string(), old: 0, new: first.len(), z: z1 });
        late.push(Out { path: CHILD_AGELESS_02_PATH.to_string(), old: 0, new: second.len(), z: z2 });
    }
    if o.adult_needs_child_anims() {
        let raw: Vec<u8> = build_adult_archive(rf)?;
        let z: Vec<u8> = zs::compress_raw(&raw, Some(ANIM_DICT))?;
        late.push(Out { path: ADULT_AGELESS_PATH.to_string(), old: 0, new: raw.len(), z });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path as P;

    use super::*;

    #[test]
    fn retargeted_archives_have_no_native_overlap_and_match_target_skeleton_proportions() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let child_bones: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(CHILD_MODEL).unwrap()).unwrap();
        let adult_bones: BM<String, [f32; 3]> = skeleton_bones(&rf.read_zs(ADULT_MODEL).unwrap()).unwrap();

        let mut child_native: BS<String> = BS::new();
        for f in CHILD_FILES {
            clip_names(&rf.read_zs(f).unwrap(), &mut child_native).unwrap();
        }
        let (child_one, child_two): (Vec<u8>, Vec<u8>) = build_child_archives(&mut rf).unwrap();
        let mut saw_bow: bool = false;
        let mut saw_hook: bool = false;
        let mut saw_hammer: bool = false;
        let mut saw_boot: bool = false;
        let mut total_child_clips: usize = 0;
        for child_out in [&child_one, &child_two] {
            assert_eq!(&child_out[..4], b"FRES");
            assert!(child_out.len() < 52_000_000, "child archive too large: {}", child_out.len());
            let secs: Vec<Section> = rlt::read(child_out).unwrap();
            assert_eq!(secs.len(), 6);
            assert!(!secs[0].slots.is_empty());
            let cnt: usize = u16_at(child_out, 0xe2).unwrap() as usize;
            assert!(cnt > 200 && cnt <= 550, "child archive clip count out of range: {cnt}");
            total_child_clips += cnt;
            let arr: usize = ptr_at(child_out, 0x58).unwrap();
            for i in 0..cnt {
                let fo: usize = arr + i * FSKA_SIZE;
                let cn: String = name(child_out, ptr_at(child_out, fo + 0x08).unwrap()).unwrap();
                assert!(!child_native.contains(&cn), "overlaps native child clip {cn}");
                if cn == "Hook_Aim" {
                    saw_hook = true;
                }
                if cn == "Hammer_Attack_Left1_Advance" {
                    saw_hammer = true;
                }
                if cn.starts_with("Heavy_") || cn.starts_with("Hover_") {
                    saw_boot = true;
                }
                if cn == "Wait_Bow" {
                    saw_bow = true;
                    let ba: usize = ptr_at(child_out, fo + 0x28).unwrap();
                    let bcnt: usize = u16_at(child_out, fo + 0x4c).unwrap() as usize;
                    for bi in 0..bcnt {
                        let bo: usize = ba + bi * BONE_ANIM_SIZE;
                        let bn: String = name(child_out, ptr_at(child_out, bo).unwrap()).unwrap();
                        if bn == "Spine_2" {
                            let bp: usize = ptr_at(child_out, bo + 0x10).unwrap();
                            let tx: f32 = f32_at(child_out, bp + 28).unwrap();
                            assert!((tx - child_bones["Spine_2"][0]).abs() < 0.001, "Spine_2 tx={tx}");
                        }
                        if bn == "Skl_Root" {
                            let bp: usize = ptr_at(child_out, bo + 0x10).unwrap();
                            let ty: f32 = f32_at(child_out, bp + 32).unwrap();
                            assert!(ty > 0.45 && ty < 0.65, "Skl_Root ty={ty}");
                        }
                        if bn == "Weapon_R" {
                            let bp: usize = ptr_at(child_out, bo + 0x10).unwrap();
                            let tx: f32 = f32_at(child_out, bp + 28).unwrap();
                            let ty: f32 = f32_at(child_out, bp + 32).unwrap();
                            let tz: f32 = f32_at(child_out, bp + 36).unwrap();
                            assert!(tx > -0.10 && tx < -0.04, "Weapon_R tx={tx}");
                            assert!(ty.abs() < 0.03, "Weapon_R ty={ty}");
                            assert!(tz > -0.06 && tz < 0.0, "Weapon_R tz={tz}");
                        }
                    }
                }
            }
        }
        assert!(total_child_clips > 900);
        assert!(saw_bow && saw_hook && saw_hammer && saw_boot);

        let mut adult_native: BS<String> = BS::new();
        for f in ADULT_FILES {
            clip_names(&rf.read_zs(f).unwrap(), &mut adult_native).unwrap();
        }
        let adult_out: Vec<u8> = build_adult_archive(&mut rf).unwrap();
        assert_eq!(&adult_out[..4], b"FRES");
        let acnt: usize = u16_at(&adult_out, 0xe2).unwrap() as usize;
        assert!(acnt > 300);
        let aarr: usize = ptr_at(&adult_out, 0x58).unwrap();
        let mut saw_boom: bool = false;
        for i in 0..acnt {
            let fo: usize = aarr + i * FSKA_SIZE;
            let cn: String = name(&adult_out, ptr_at(&adult_out, fo + 0x08).unwrap()).unwrap();
            assert!(!adult_native.contains(&cn), "overlaps native adult clip {cn}");
            if cn == "Wait_Boomerang" {
                saw_boom = true;
                let ba: usize = ptr_at(&adult_out, fo + 0x28).unwrap();
                let bcnt: usize = u16_at(&adult_out, fo + 0x4c).unwrap() as usize;
                for bi in 0..bcnt {
                    let bo: usize = ba + bi * BONE_ANIM_SIZE;
                    let bn: String = name(&adult_out, ptr_at(&adult_out, bo).unwrap()).unwrap();
                    if bn == "Spine_2" {
                        let bp: usize = ptr_at(&adult_out, bo + 0x10).unwrap();
                        let tx: f32 = f32_at(&adult_out, bp + 28).unwrap();
                        assert!((tx - adult_bones["Spine_2"][0]).abs() < 0.001, "Spine_2 tx={tx}");
                    }
                }
            }
        }
        assert!(saw_boom);
    }
}
