use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::sarc;

use crate::diff::{KINDS, hash_of};
use crate::library::Library;
use crate::maps::{Def, vec3};

const MAX_BYML_FIELDS: usize = 100;
const MAX_DEPTH: usize = 10;

pub(crate) fn ainb_type_name(ty: u16) -> Option<&'static str> {
    Some(match ty {
        1 => "S32Selector",
        2 => "Sequential",
        3 => "Simultaneous",
        4 => "F32Selector",
        5 => "StringSelector",
        6 => "RandomSelector",
        7 => "BoolSelector",
        8 => "Fork",
        9 => "Join",
        10 => "Alert",
        20 => "Expression",
        100 => "ModuleIF_Input_S32",
        101 => "ModuleIF_Input_Bool",
        102 => "ModuleIF_Input_F32",
        103 => "ModuleIF_Input_String",
        104 => "ModuleIF_Input_Vec3f",
        105 => "ModuleIF_Input_UserDefined",
        200 => "ModuleIF_Output_S32",
        201 => "ModuleIF_Output_Bool",
        202 => "ModuleIF_Output_F32",
        203 => "ModuleIF_Output_String",
        204 => "ModuleIF_Output_Vec3f",
        205 => "ModuleIF_Output_UserDefined",
        300 => "ModuleIF_Child",
        400 => "StateEnd",
        500 => "SplitTiming",
        _ => return None,
    })
}

fn short_op(cls: &str) -> Option<&'static str> {
    match cls {
        "OperateAND" | "OperateANDFixInputTrue" | "OperateANDPulse" => Some("AND"),
        "OperateOR" | "OperateORFixInputTrue" | "OperateORPulse" => Some("OR"),
        "OperateInvertBool" | "OperateInvertBoolFixInputTrue" | "OperateInvertBoolPulse" => Some("InvertBool"),
        _ => None,
    }
}

fn u16_le(b: &[u8], o: usize) -> Res<u16> {
    let s: &[u8] = b.get(o..o + 2).ok_or(Error::Format("ainb: truncated u16"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn i16_le(b: &[u8], o: usize) -> Res<i16> {
    Ok(u16_le(b, o)? as i16)
}

fn u32_le(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(Error::Format("ainb: truncated u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn i32_le(b: &[u8], o: usize) -> Res<i32> {
    Ok(u32_le(b, o)? as i32)
}

fn f32_le(b: &[u8], o: usize) -> Res<f32> {
    Ok(f32::from_bits(u32_le(b, o)?))
}

fn cstr(b: &[u8], pool: usize, off: u32) -> String {
    let start: usize = pool.saturating_add(off as usize);
    if start >= b.len() {
        return String::new();
    }
    let end: usize = b[start..].iter().position(|&c| c == 0).map_or(b.len(), |i| start + i);
    String::from_utf8_lossy(&b[start..end]).into_owned()
}

fn read_val(b: &[u8], pool: usize, k: usize, o: usize) -> Json {
    match k {
        0 => i32_le(b, o).map(|v| Json::Int(v as i64)).unwrap_or(Json::Null),
        1 => u32_le(b, o).map(|v| Json::Bool(v != 0)).unwrap_or(Json::Null),
        2 => f32_le(b, o)
            .map(|v| {
                let r: f64 = ((v as f64) * 10000.0).round() / 10000.0;
                if r.is_finite() { Json::Num(r) } else { Json::Null }
            })
            .unwrap_or(Json::Null),
        3 => u32_le(b, o).map(|v| Json::from(cstr(b, pool, v))).unwrap_or(Json::Null),
        4 => {
            if let (Ok(x), Ok(y), Ok(z)) = (f32_le(b, o), f32_le(b, o + 4), f32_le(b, o + 8)) {
                let r = |v: f32| Json::Num(((v as f64) * 10000.0).round() / 10000.0);
                Json::Arr(vec![r(x), r(y), r(z)])
            } else {
                Json::Null
            }
        }
        _ => Json::Null,
    }
}

pub(crate) struct AinbIn {
    pub(crate) k: usize,
    pub(crate) name: String,
    pub(crate) val: Json,
    pub(crate) src: Vec<(usize, String)>,
}

pub(crate) struct AinbEl {
    pub(crate) i: usize,
    pub(crate) ty: u16,
    pub(crate) cls: String,
    pub(crate) props: BM<String, Json>,
    pub(crate) ins: Vec<AinbIn>,
    pub(crate) outs: Vec<(usize, String)>,
    pub(crate) plugs: Vec<(u8, usize, String)>,
}

pub(crate) fn parse_ainb(b: &[u8]) -> Res<Vec<AinbEl>> {
    if b.len() < 0x74 || &b[..4] != b"AIB " || u32_le(b, 4)? != 0x408 {
        return Err(Error::Format("not an ainb 0x408"));
    }
    const PSZ: [usize; 6] = [12, 12, 12, 12, 20, 12];
    const INSZ: [usize; 6] = [16, 16, 16, 16, 24, 20];
    const OUTSZ: [usize; 6] = [4, 4, 4, 4, 4, 8];

    let ncmd: usize = u32_le(b, 0xC)? as usize;
    let n: usize = u32_le(b, 0x10)? as usize;
    let pool: usize = u32_le(b, 0x24)? as usize;
    let prop: usize = u32_le(b, 0x2C)? as usize;
    let io: usize = u32_le(b, 0x34)? as usize;
    let mp: usize = u32_le(b, 0x38)? as usize;
    let eb: usize = 0x74 + 0x18 * ncmd;

    let mut pt: [usize; 6] = [0; 6];
    for k in 0..6 {
        pt[k] = u32_le(b, prop + 4 * k)? as usize;
    }
    let mut ip: [usize; 12] = [0; 12];
    for j in 0..12 {
        ip[j] = u32_le(b, io + 4 * j)? as usize;
    }

    struct RawIn {
        k: usize,
        name: String,
        val: Json,
        src: i16,
        pl: i16,
    }
    let mut els: Vec<AinbEl> = Vec::with_capacity(n);
    let mut raw_ins: Vec<Vec<RawIn>> = Vec::with_capacity(n);

    for i in 0..n {
        let o: usize = eb + 0x3C * i;
        let ty: u16 = u16_le(b, o)?;
        let cls: String = cstr(b, pool, u32_le(b, o + 8)?);
        let pp: usize = u32_le(b, o + 0x14)? as usize;
        let mut props: BM<String, Json> = BM::new();
        let mut rins: Vec<RawIn> = Vec::new();
        let mut outs: Vec<(usize, String)> = Vec::new();
        let mut plugs: Vec<(u8, usize, String)> = Vec::new();

        for k in 0..6 {
            let base: usize = u32_le(b, pp + 8 * k)? as usize;
            let cnt: usize = u32_le(b, pp + 8 * k + 4)? as usize;
            for g in base..base.saturating_add(cnt) {
                let q: usize = pt[k] + g * PSZ[k];
                if q + PSZ[k] > b.len() {
                    break;
                }
                let nm: String = cstr(b, pool, u32_le(b, q)?);
                let v: Json = read_val(b, pool, k, q + 8);
                if !matches!(&v, Json::Null) && v.as_str() != Some("") {
                    props.insert(nm, v);
                }
            }
        }
        for k in 0..6 {
            let ib: usize = u32_le(b, pp + 0x30 + 16 * k)? as usize;
            let ic: usize = u32_le(b, pp + 0x30 + 16 * k + 4)? as usize;
            let ob: usize = u32_le(b, pp + 0x30 + 16 * k + 8)? as usize;
            let oc: usize = u32_le(b, pp + 0x30 + 16 * k + 12)? as usize;
            for g in ib..ib.saturating_add(ic) {
                let q: usize = ip[2 * k] + g * INSZ[k];
                if q + INSZ[k] > b.len() {
                    break;
                }
                let nm: String = cstr(b, pool, u32_le(b, q)?);
                let (src, pl, val) = if k == 5 {
                    (i16_le(b, q + 8)?, i16_le(b, q + 10)?, Json::Null)
                } else {
                    (i16_le(b, q + 4)?, i16_le(b, q + 6)?, read_val(b, pool, k, q + 12))
                };
                rins.push(RawIn { k, name: nm, val, src, pl });
            }
            for g in ob..ob.saturating_add(oc) {
                let q: usize = ip[2 * k + 1] + g * OUTSZ[k];
                if q + 4 > b.len() {
                    break;
                }
                let nm: String = cstr(b, pool, u32_le(b, q)? & 0x3FFF_FFFF);
                outs.push((k, nm));
            }
        }
        for grp in 0..10u8 {
            let c: usize = *b.get(pp + 0x90 + 2 * grp as usize).unwrap_or(&0) as usize;
            let base: usize = *b.get(pp + 0x91 + 2 * grp as usize).unwrap_or(&0) as usize;
            for j in base..base.saturating_add(c) {
                if let Ok(q) = u32_le(b, pp + 0xA4 + 4 * j) {
                    let qu: usize = q as usize;
                    if let (Ok(tgt), Ok(so)) = (u32_le(b, qu), u32_le(b, qu + 4)) {
                        plugs.push((grp, tgt as usize, cstr(b, pool, so)));
                    }
                }
            }
        }
        els.push(AinbEl { i, ty, cls, props, ins: Vec::new(), outs, plugs });
        raw_ins.push(rins);
    }

    for i in 0..els.len() {
        let rins: Vec<RawIn> = std::mem::take(&mut raw_ins[i]);
        let mut resolved: Vec<AinbIn> = Vec::with_capacity(rins.len());
        for ri in rins {
            let mut pairs: Vec<(i16, i16)> = Vec::new();
            if ri.src <= -100 {
                let start: usize = (-100 - ri.src as i32) as usize;
                for j in 0..(ri.pl.max(0) as usize) {
                    let mo: usize = mp + 8 * (start + j);
                    if let (Ok(a), Ok(o)) = (i16_le(b, mo), i16_le(b, mo + 2)) {
                        pairs.push((a, o));
                    }
                }
            } else if ri.src >= 0 {
                pairs.push((ri.src, ri.pl));
            }
            let mut src: Vec<(usize, String)> = Vec::new();
            for (a, o) in pairs {
                if a >= 0 && (a as usize) < els.len() && o >= 0 {
                    let au: usize = a as usize;
                    let mut idx: usize = 0;
                    for (ok, onm) in &els[au].outs {
                        if *ok == ri.k {
                            if idx == o as usize {
                                src.push((au, onm.clone()));
                                break;
                            }
                            idx += 1;
                        }
                    }
                }
            }
            resolved.push(AinbIn { k: ri.k, name: ri.name, val: ri.val, src });
        }
        els[i].ins = resolved;
    }
    Ok(els)
}

fn pin_list(names: &[String]) -> Json {
    let mut seen: BS<&str> = BS::new();
    let mut out: Vec<Json> = Vec::new();
    for nm in names {
        if seen.insert(nm.as_str()) {
            out.push(Json::obj().with("name", nm.as_str().into()));
        }
    }
    Json::Arr(out)
}

pub(crate) fn flag_of(e: &AinbEl) -> Option<String> {
    for nm in ["GameDataNameBool", "GameDataNameBoolExp", "GameDataNameInt", "GameDataNameEnum"] {
        for x in &e.ins {
            if x.name == nm && x.k == 3
                && let Some(s) = x.val.as_str().filter(|s| !s.is_empty())
            {
                return Some(s.to_string());
            }
        }
    }
    None
}

struct ActorRefs<'a> {
    by_id: HM<String, (&'a Node, u64)>,
    by_path: HM<String, (&'a Node, u64)>,
    sub_prefix: HM<String, String>,
}

impl<'a> ActorRefs<'a> {
    fn from_group(g: &Node, all_actors: &HM<u64, &'a Node>) -> (Self, Vec<u64>) {
        let mut by_id: HM<String, (&'a Node, u64)> = HM::new();
        let mut by_path: HM<String, (&'a Node, u64)> = HM::new();
        let mut sub_prefix: HM<String, String> = HM::new();
        let mut refs: Vec<u64> = Vec::new();
        for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
            let rh: Option<u64> = match r.get("Reference") {
                Some(Node::U64(h)) => Some(*h),
                Some(Node::I64(h)) => Some(*h as u64),
                _ => None,
            };
            let id_opt: Option<&str> = r.get("Id").and_then(Node::as_str);
            let path_opt: Option<&str> = r.get("Path").and_then(Node::as_str);
            if let (Some(id), Some(path)) = (id_opt, path_opt)
                && let Some(pref) = path.strip_suffix("AiGroup")
            {
                sub_prefix.insert(id.to_string(), pref.to_string());
                sub_prefix.insert(path.trim_end_matches("/AiGroup").to_string(), pref.to_string());
            }
            if let Some(h) = rh {
                refs.push(h);
                if let Some(a) = all_actors.get(&h) {
                    if let Some(id) = id_opt {
                        by_id.insert(id.to_string(), (*a, h));
                    }
                    if let Some(path) = path_opt {
                        by_path.insert(path.to_string(), (*a, h));
                    }
                }
            }
        }
        (Self { by_id, by_path, sub_prefix }, refs)
    }

    fn resolve(&self, ref_prefix: &str, inst: &str) -> Option<(&'a Node, u64)> {
        if !ref_prefix.is_empty() {
            let full: String = format!("{ref_prefix}{inst}");
            if let Some(v) = self.by_path.get(&full) {
                return Some(*v);
            }
        }
        self.by_path.get(inst).or_else(|| self.by_id.get(inst)).copied()
    }

    fn child_prefix(&self, ref_prefix: &str, inst: &str) -> String {
        if !ref_prefix.is_empty() {
            let full: String = format!("{ref_prefix}{inst}");
            if let Some(p) = self.sub_prefix.get(&full) {
                return p.clone();
            }
        }
        if let Some(p) = self.sub_prefix.get(inst) {
            return p.clone();
        }
        format!("{ref_prefix}{inst}/")
    }
}

fn read_ainb_module(lib: &mut Library, cls: &str, base_dir: &str, mod_idx: Option<usize>) -> Option<(String, Vec<u8>)> {
    let clean: &str = cls.trim_start_matches("Work/");
    let fname: String = if clean.ends_with(".ainb") {
        clean.to_string()
    } else if clean.ends_with(".ain") {
        format!("{clean}b")
    } else {
        format!("{clean}.ainb")
    };
    let mut tries: Vec<String> = Vec::new();
    if fname.contains('/') {
        tries.push(fname.clone());
    }
    let tail: &str = fname.rsplit('/').next().unwrap_or(&fname);
    for dir in [base_dir, "Logic", "AI", "Sequence"] {
        let rel: String = format!("{dir}/{tail}");
        if !tries.contains(&rel) {
            tries.push(rel);
        }
    }
    for rel in tries {
        if let Some(mi) = mod_idx
            && let Some(m) = lib.mods.get(mi)
            && let Ok(Some(b)) = m.read(&rel)
        {
            return Some((rel, b));
        }
        if let Ok(Some(b)) = lib.fs.read_opt(&rel) {
            return Some((rel, b));
        }
    }
    None
}

fn el_cls(e: &AinbEl) -> String {
    if !e.cls.is_empty() {
        e.cls.clone()
    } else if e.ty != 0 {
        ainb_type_name(e.ty).map(str::to_string).unwrap_or_else(|| format!("NodeType_{}", e.ty))
    } else {
        String::new()
    }
}

fn border_pin_name(e: &AinbEl, fallback: &str) -> String {
    e.props
        .get("Name")
        .and_then(Json::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| e.outs.first().map(|x| x.1.as_str()).filter(|s| !s.is_empty()))
        .or_else(|| e.ins.first().map(|x| x.name.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or(fallback)
        .to_string()
}

struct GraphBuild {
    nodes_out: Vec<Json>,
    frames_out: Vec<Json>,
    wires_set: BS<(String, String, String, String, &'static str, String)>,
    gd_reads: BM<String, Vec<String>>,
    gd_writes: BM<String, Vec<String>>,
    classes: BM<String, usize>,
    enemies: BM<String, usize>,
    rep: HM<u64, String>,
    node_ins: HM<String, Vec<String>>,
    node_outs: HM<String, Vec<String>>,
    frame_ins: HM<String, Vec<String>>,
    frame_outs: HM<String, Vec<String>>,
}

impl GraphBuild {
    fn new() -> Self {
        Self {
            nodes_out: Vec::new(),
            frames_out: Vec::new(),
            wires_set: BS::new(),
            gd_reads: BM::new(),
            gd_writes: BM::new(),
            classes: BM::new(),
            enemies: BM::new(),
            rep: HM::new(),
            node_ins: HM::new(),
            node_outs: HM::new(),
            frame_ins: HM::new(),
            frame_outs: HM::new(),
        }
    }

    fn expand(
        &mut self,
        els: &[AinbEl],
        prefix: &str,
        parent_frame: Option<&str>,
        ref_prefix: &str,
        depth: usize,
        include_plugs: bool,
        base_dir: &str,
        lib: Option<&mut Library>,
        mod_idx: Option<usize>,
        actor_refs: Option<&ActorRefs<'_>>,
    ) {
        let mut lib_opt: Option<&mut Library> = lib;
        let id_of = |i: usize| -> String {
            if prefix.is_empty() { i.to_string() } else { format!("{prefix}/{i}") }
        };

        let mut in_border: HM<usize, String> = HM::new();
        let mut out_border: HM<usize, String> = HM::new();
        let mut sub_calls: HM<usize, (String, String, Vec<AinbEl>, String)> = HM::new();

        for e in els {
            let cls: String = el_cls(e);
            if let Some(pf) = parent_frame {
                if cls.starts_with("ModuleIF_Input_") {
                    let pin: String = border_pin_name(e, "in");
                    in_border.insert(e.i, pin.clone());
                    let fins: &mut Vec<String> = self.frame_ins.entry(pf.to_string()).or_default();
                    if !fins.contains(&pin) {
                        fins.push(pin);
                    }
                    continue;
                }
                if cls.starts_with("ModuleIF_Output_") {
                    let pin: String = border_pin_name(e, "out");
                    out_border.insert(e.i, pin.clone());
                    let fouts: &mut Vec<String> = self.frame_outs.entry(pf.to_string()).or_default();
                    if !fouts.contains(&pin) {
                        fouts.push(pin);
                    }
                    continue;
                }
            }
            if depth < MAX_DEPTH
                && (cls.ends_with(".module") || cls.ends_with(".module.ainb"))
                && let Some(l) = lib_opt.as_deref_mut()
                && let Some((rel, bytes)) = read_ainb_module(l, &cls, base_dir, mod_idx)
                && let Ok(child_els) = parse_ainb(&bytes)
            {
                let fid: String = id_of(e.i);
                let inst: String = e.props.get("InstanceName").and_then(Json::as_str).unwrap_or("").to_string();
                let fins: &mut Vec<String> = self.frame_ins.entry(fid.clone()).or_default();
                for x in &e.ins {
                    if !fins.contains(&x.name) {
                        fins.push(x.name.clone());
                    }
                }
                let fouts: &mut Vec<String> = self.frame_outs.entry(fid.clone()).or_default();
                for (_, op) in &e.outs {
                    if !fouts.contains(op) {
                        fouts.push(op.clone());
                    }
                }
                sub_calls.insert(e.i, (fid, rel, child_els, inst));
            }
        }

        for e in els {
            if in_border.contains_key(&e.i) {
                continue;
            }
            let nid: String = id_of(e.i);
            let cls: String = el_cls(e);
            let is_out_b: bool = out_border.contains_key(&e.i);
            let is_sub: bool = sub_calls.contains_key(&e.i);

            if !is_out_b && !is_sub {
                *self.classes.entry(cls.clone()).or_insert(0) += 1;
            }

            let mut ins: Vec<String> = e.ins.iter().map(|x| x.name.clone()).collect();
            let mut outs: Vec<String> = e.outs.iter().map(|x| x.1.clone()).collect();

            for x in &e.ins {
                for (s, op) in &x.src {
                    let (src_id, src_pin): (String, String) = if let Some(bp) = in_border.get(s)
                        && let Some(pf) = parent_frame
                    {
                        (pf.to_string(), bp.clone())
                    } else if let Some((sfid, _, _, _)) = sub_calls.get(s) {
                        (sfid.clone(), op.clone())
                    } else {
                        (id_of(*s), op.clone())
                    };
                    let (dst_id, dst_pin): (String, String) = if let Some(bp) = out_border.get(&e.i)
                        && let Some(pf) = parent_frame
                    {
                        (pf.to_string(), bp.clone())
                    } else if let Some((sfid, _, _, _)) = sub_calls.get(&e.i) {
                        (sfid.clone(), x.name.clone())
                    } else {
                        (nid.clone(), x.name.clone())
                    };
                    self.wires_set.insert((src_id, src_pin, dst_id, dst_pin, "signal", String::new()));
                }
            }

            if include_plugs && !e.plugs.is_empty() && !is_out_b {
                let unnamed_exec: usize = e.plugs.iter().filter(|(g, _, t)| (*g == 2 || *g == 3) && t.is_empty()).count();
                let mut ci: usize = 0;
                for (g, tgt, txt) in &e.plugs {
                    if *tgt >= els.len() || in_border.contains_key(tgt) {
                        continue;
                    }
                    let is_exec: bool = *g == 2 || *g == 3;
                    let kind: &'static str = if is_exec { "exec" } else { "signal" };
                    let out_pin: String = if !txt.is_empty() {
                        txt.clone()
                    } else if is_exec {
                        ci += 1;
                        if unnamed_exec > 1 { format!("Child {ci}") } else { "Exec".to_string() }
                    } else if *g == 0 {
                        "Out".to_string()
                    } else if *g == 4 {
                        "Msg".to_string()
                    } else if *g == 5 {
                        "Input".to_string()
                    } else {
                        format!("Plug{g}")
                    };
                    let in_pin: String = if is_exec { "Exec".to_string() } else { "In".to_string() };
                    let dst_id: String = if let Some((sfid, _, _, _)) = sub_calls.get(tgt) {
                        let fins: &mut Vec<String> = self.frame_ins.entry(sfid.clone()).or_default();
                        if !fins.contains(&in_pin) {
                            fins.insert(0, in_pin.clone());
                        }
                        sfid.clone()
                    } else {
                        id_of(*tgt)
                    };
                    self.wires_set.insert((nid.clone(), out_pin.clone(), dst_id.clone(), in_pin.clone(), kind, txt.clone()));
                    if is_exec {
                        if !outs.contains(&out_pin) {
                            outs.insert(0, out_pin);
                        }
                        if !sub_calls.contains_key(tgt) {
                            let tin: &mut Vec<String> = self.node_ins.entry(dst_id).or_default();
                            if !tin.contains(&in_pin) {
                                tin.insert(0, in_pin);
                            }
                        }
                    } else {
                        if !outs.contains(&out_pin) {
                            outs.push(out_pin);
                        }
                        if !sub_calls.contains_key(tgt) {
                            let tin: &mut Vec<String> = self.node_ins.entry(dst_id).or_default();
                            if !tin.contains(&in_pin) {
                                tin.push(in_pin);
                            }
                        }
                    }
                }
            }

            if is_out_b || is_sub {
                continue;
            }

            if let Some(fl) = flag_of(e) {
                if cls.starts_with("Hold") {
                    self.gd_reads.entry(fl).or_default().push(nid.clone());
                } else if cls.starts_with("Trigger") {
                    self.gd_writes.entry(fl).or_default().push(nid.clone());
                }
            }

            if let (Some(arefs), Some(inst)) = (actor_refs, e.props.get("InstanceName").and_then(Json::as_str))
                && let Some((_, h)) = arefs.resolve(ref_prefix, inst)
            {
                self.rep.entry(h).or_insert_with(|| nid.clone());
            }

            self.node_ins.entry(nid.clone()).or_default().extend(ins.drain(..));
            self.node_outs.entry(nid.clone()).or_default().extend(outs.drain(..));
        }

        let mut ordered_subs: Vec<(usize, String, String, Vec<AinbEl>, String)> =
            sub_calls.into_iter().map(|(i, (fid, rel, cels, inst))| (i, fid, rel, cels, inst)).collect();
        ordered_subs.sort_by_key(|x| x.0);
        for (_, fid, rel, child_els, inst) in ordered_subs {
            let child_pref: String = if let Some(arefs) = actor_refs && !inst.is_empty() {
                arefs.child_prefix(ref_prefix, &inst)
            } else {
                String::new()
            };
            self.expand(
                &child_els,
                &fid,
                Some(&fid),
                &child_pref,
                depth + 1,
                include_plugs,
                base_dir,
                lib_opt.as_deref_mut(),
                mod_idx,
                actor_refs,
            );
            let fins: Json = pin_list(self.frame_ins.get(&fid).map_or(&[], Vec::as_slice));
            let fouts: Json = pin_list(self.frame_outs.get(&fid).map_or(&[], Vec::as_slice));
            let fobj: Json = Json::obj()
                .with("id", fid.as_str().into())
                .with("file", rel.as_str().into())
                .with("parent", parent_frame.map(Json::from).unwrap_or(Json::Null))
                .with("ins", fins)
                .with("outs", fouts);
            self.frames_out.push(fobj);
        }

        for e in els {
            if in_border.contains_key(&e.i) || out_border.contains_key(&e.i) {
                continue;
            }
            let nid: String = id_of(e.i);
            if self.frame_ins.contains_key(&nid) || self.frame_outs.contains_key(&nid) {
                continue;
            }
            let cls: String = el_cls(e);
            let mut params: Json = Json::obj();
            for (k, v) in &e.props {
                params.put(k, v.clone());
            }
            for x in &e.ins {
                if (x.k == 3 || x.src.is_empty()) && !matches!(&x.val, Json::Null) && x.val.as_str() != Some("") {
                    params.put(&x.name, x.val.clone());
                }
            }
            let mut nobj: Json = Json::obj()
                .with("id", nid.as_str().into())
                .with("cls", cls.as_str().into())
                .with("module", parent_frame.map(Json::from).unwrap_or(Json::Null))
                .with("params", params)
                .with("ins", pin_list(self.node_ins.get(&nid).map_or(&[], Vec::as_slice)))
                .with("outs", pin_list(self.node_outs.get(&nid).map_or(&[], Vec::as_slice)));
            if let Some(sh) = short_op(&cls) {
                nobj.put("short", sh.into());
            }
            if include_plugs && e.ty != 0 {
                nobj.put("ntype", Json::Int(e.ty as i64));
            }
            if let (Some(arefs), Some(inst)) = (actor_refs, e.props.get("InstanceName").and_then(Json::as_str))
                && let Some((a, h)) = arefs.resolve(ref_prefix, inst)
            {
                let mut act: Json = Json::obj()
                    .with("gyaml", a.get("Gyaml").and_then(Node::as_str).unwrap_or("").into())
                    .with("hash", format!("{h:016x}").into())
                    .with("dec_hash", h.to_string().into())
                    .with("instance", inst.into());
                if let Some(p) = vec3(a.get("Translate")) {
                    act.put("pos", Json::Arr(p.iter().map(|v| Json::Num((v * 1000.0).round() / 1000.0)).collect()));
                }
                if let Some(sc) = vec3(a.get("Scale")) {
                    act.put("scale", Json::Arr(sc.iter().map(|v| Json::Num((v * 1000.0).round() / 1000.0)).collect()));
                }
                if let Some(ev) = a.get("Dynamic").and_then(|d| d.get("RequestEventName")).and_then(Node::as_str) {
                    act.put("dynamic", Json::obj().with("RequestEventName", ev.into()));
                }
                nobj.put("actor", act);
            }
            self.nodes_out.push(nobj);
        }
    }
}

fn build_ainb_record(
    els: &[AinbEl],
    key: &str,
    include_plugs: bool,
    base_dir: &str,
    lib: Option<&mut Library>,
    mod_idx: Option<usize>,
    actor_refs: Option<&ActorRefs<'_>>,
    refs: &[u64],
    all_actors: Option<&HM<u64, &Node>>,
) -> (Json, BM<String, usize>, BM<String, usize>) {
    let mut gb: GraphBuild = GraphBuild::new();
    gb.expand(els, "", None, "", 0, include_plugs, base_dir, lib, mod_idx, actor_refs);

    if let Some(all_a) = all_actors {
        let ref_set: BS<u64> = refs.iter().copied().collect();
        for &h in refs {
            if let Some(a) = all_a.get(&h) {
                if let Some(gy) = a.get("Gyaml").and_then(Node::as_str)
                    && gy.starts_with("Enemy_")
                {
                    *gb.enemies.entry(gy.to_string()).or_insert(0) += 1;
                }
                if let Some(a_nid) = gb.rep.get(&h).cloned() {
                    for l in a.get("Links").and_then(Node::as_arr).unwrap_or(&[]) {
                        let dst: Option<u64> = hash_of(l.get("Dst").unwrap_or(&Node::Null)).or_else(|| match l.get("Dst") {
                            Some(Node::U64(v)) => Some(*v),
                            Some(Node::I64(v)) => Some(*v as u64),
                            _ => None,
                        });
                        if let Some(d) = dst
                            && ref_set.contains(&d)
                            && let Some(b_nid) = gb.rep.get(&d).cloned()
                        {
                            let nm: String = l.get("Name").and_then(Node::as_str).unwrap_or("").to_string();
                            gb.wires_set.insert((a_nid.clone(), "Links".into(), b_nid.clone(), "Links".into(), "link", nm));
                            gb.node_outs.entry(a_nid.clone()).or_default().push("Links".into());
                            gb.node_ins.entry(b_nid).or_default().push("Links".into());
                        }
                    }
                }
            }
        }
    }

    for nobj in &mut gb.nodes_out {
        if let Some(nid) = nobj.get("id").and_then(Json::as_str).map(str::to_string) {
            if let Some(v) = gb.node_ins.get(&nid) {
                nobj.put("ins", pin_list(v));
            }
            if let Some(v) = gb.node_outs.get(&nid) {
                nobj.put("outs", pin_list(v));
            }
        }
    }

    let mut wires_out: Vec<Json> = Vec::with_capacity(gb.wires_set.len());
    for (fa, fp, ta, tp, kind, nm) in gb.wires_set {
        let mut w: Json = Json::obj()
            .with("from", Json::Arr(vec![fa.into(), fp.into()]))
            .with("to", Json::Arr(vec![ta.into(), tp.into()]))
            .with("kind", kind.into());
        if !nm.is_empty() {
            w.put("name", nm.into());
        }
        wires_out.push(w);
    }

    let mut gd: Json = Json::obj();
    let flags: BS<&String> = gb.gd_reads.keys().chain(gb.gd_writes.keys()).collect();
    for fl in flags {
        let r: Vec<Json> = gb.gd_reads.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
        let w: Vec<Json> = gb.gd_writes.get(fl).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
        gd.put(fl, Json::obj().with("reads", Json::Arr(r)).with("writes", Json::Arr(w)));
    }

    let rec: Json = Json::obj()
        .with("key", key.into())
        .with("nodes", Json::Arr(gb.nodes_out))
        .with("frames", Json::Arr(gb.frames_out))
        .with("wires", Json::Arr(wires_out))
        .with("gamedata", gd);
    (rec, gb.classes, gb.enemies)
}

pub(crate) fn read_logic_bytes(lib: &mut Library, logic_path: &str, mod_idx: Option<usize>) -> Option<Vec<u8>> {
    let stem: &str = logic_path.rsplit('/').next().unwrap_or(logic_path);
    let fname: String = if stem.ends_with(".ainb") {
        stem.to_string()
    } else if stem.ends_with(".ain") {
        format!("{stem}b")
    } else {
        format!("{stem}.ainb")
    };
    let rel: String = format!("Logic/{fname}");
    if let Some(mi) = mod_idx
        && let Some(m) = lib.mods.get(mi)
        && let Ok(Some(b)) = m.read(&rel)
    {
        return Some(b);
    }
    lib.fs.read_opt(&rel).ok().flatten()
}

pub(crate) fn read_banc_docs(lib: &mut Library, d: &Def, mod_idx: Option<usize>) -> Vec<(String, Node)> {
    let mut out: Vec<(String, Node)> = Vec::new();
    for k in KINDS {
        let rel: String = d.banc_rel(k);
        let modded: Option<Node> = mod_idx
            .and_then(|mi| lib.mods.get(mi).cloned())
            .and_then(|m| m.read(&rel).ok().flatten())
            .and_then(|b| lib.fs.unpack(&b).ok())
            .and_then(|u| Byml::view(&u).ok());
        if let Some(n) = modded {
            out.push((rel, n));
        } else if let Ok(n) = lib.fs.view(&rel) {
            out.push((rel, n));
        }
    }
    out
}

fn room_of(g: &Node) -> Json {
    match g.get("Dynamic").and_then(|d| d.get("DungeonRoomID")) {
        Some(Node::I32(v)) => Json::Int(*v as i64),
        Some(Node::U32(v)) => Json::Int(*v as i64),
        Some(Node::I64(v)) => Json::Int(*v),
        Some(Node::U64(v)) => Json::Int(*v as i64),
        _ => Json::Null,
    }
}

pub fn map_graphs(lib: &mut Library, map_name: &str, mod_idx: Option<usize>) -> Res<Json> {
    let matching: Vec<Def> = lib.defs.iter().filter(|d| !d.variant && (d.base == map_name || d.area == map_name)).cloned().collect();
    if matching.is_empty() {
        return Err(Error::Msg(format!("no map named {map_name}")));
    }
    let mut groups_obj: Json = Json::obj();
    for d in matching {
        let docs: Vec<(String, Node)> = read_banc_docs(lib, &d, mod_idx);
        let mut all_actors: HM<u64, &Node> = HM::new();
        for (_, doc) in &docs {
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if let Some(h) = hash_of(a) {
                    all_actors.insert(h, a);
                }
            }
        }
        for (rel, doc) in &docs {
            let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
            for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(logic) = g.get("Logic").and_then(Node::as_str) else {
                    continue;
                };
                let gh: u64 = hash_of(g).unwrap_or(0);
                let key: String = format!("{file_stem}#{gh}");
                let Some(bytes) = read_logic_bytes(lib, logic, mod_idx) else {
                    continue;
                };
                let Ok(els) = parse_ainb(&bytes) else {
                    continue;
                };
                let (actor_refs, refs): (ActorRefs<'_>, Vec<u64>) = ActorRefs::from_group(g, &all_actors);
                let (mut rec, _, enemies) = build_ainb_record(
                    &els,
                    &key,
                    false,
                    "Logic",
                    Some(lib),
                    mod_idx,
                    Some(&actor_refs),
                    &refs,
                    Some(&all_actors),
                );
                rec.put("map", d.area.as_str().into());
                rec.put("scene", d.base.as_str().into());
                rec.put("file", file_stem.as_str().into());
                rec.put("logic", logic.rsplit('/').next().unwrap_or(logic).trim_end_matches(".ain").trim_end_matches(".ainb").into());
                rec.put("room", room_of(g));
                rec.put("hash", format!("{gh:016x}").into());
                rec.put("gates", Json::Arr(Vec::new()));
                let mut eobj: Json = Json::obj();
                for (ek, ec) in enemies {
                    eobj.put(&ek, Json::Int(ec as i64));
                }
                rec.put("enemies", eobj);
                rec.put("cosmetic", Json::obj().with("nodes", Json::Int(0)).with("wires", Json::Int(0)));
                groups_obj.put(&key, rec);
            }
        }
    }
    Ok(Json::obj().with("map", map_name.into()).with("groups", groups_obj))
}

fn classify_member(p: &str) -> &'static str {
    if p.starts_with("AI/") {
        if p.contains(".brain.") { return "brain"; }
        if p.contains(".actionseq.") || p.contains(".interruptseq.") { return "actionseq"; }
        if p.ends_with(".module.ainb") { return "module"; }
        return "action";
    }
    if p.starts_with("BSA/") || p.starts_with("Game/BSA/") { return "bsa"; }
    if p.starts_with("Perception/") || p.starts_with("Attention/") || p.contains("/Perception") || p.contains("/TargetParam/") { return "perception"; }
    if p.starts_with("Phive/") || p.starts_with("Chemical/") || p.starts_with("Component/Physics/") { return "physics"; }
    if p.starts_with("Actor/") { return "actor"; }
    if p.starts_with("Component/ModelInfo/") || p.starts_with("Component/AnimationParam/") || p.starts_with("Component/ASInfo/") { return "model"; }
    if p.starts_with("Component/") || p.starts_with("GameParameter/") || p.starts_with("GameBalance/") || p.starts_with("Life/") || p.starts_with("Drop/") { return "params"; }
    "other"
}

fn flatten_node(n: &Node, prefix: &str, out: &mut BM<String, Json>) {
    if out.len() >= MAX_BYML_FIELDS {
        return;
    }
    match n {
        Node::Map(m) => {
            for (k, v) in m {
                let p: String = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten_node(v, &p, out);
            }
        }
        Node::Arr(a) => {
            if a.len() <= 4 && a.iter().all(|x| !matches!(x, Node::Map(_) | Node::Arr(_))) {
                let arr: Vec<Json> = a.iter().map(node_to_json).collect();
                out.insert(if prefix.is_empty() { "$".into() } else { prefix.into() }, Json::Arr(arr));
            } else {
                for (i, v) in a.iter().take(20).enumerate() {
                    flatten_node(v, &format!("{prefix}[{i}]"), out);
                }
            }
        }
        _ => {
            out.insert(if prefix.is_empty() { "$".into() } else { prefix.into() }, node_to_json(n));
        }
    }
}

fn node_to_json(n: &Node) -> Json {
    match n {
        Node::Null => Json::Null,
        Node::Bool(b) => Json::Bool(*b),
        Node::I32(v) => Json::Int(*v as i64),
        Node::U32(v) => Json::Int(*v as i64),
        Node::I64(v) => Json::Int(*v),
        Node::U64(v) => Json::from(v.to_string()),
        Node::F32(v) => Json::Num(((*v as f64) * 10000.0).round() / 10000.0),
        Node::F64(v) => Json::Num((v * 10000.0).round() / 10000.0),
        Node::Str(s) => Json::from(s.as_str()),
        _ => Json::from("..."),
    }
}

fn actor_category(stem: &str) -> &'static str {
    if stem.starts_with("Enemy_") { return "Enemy"; }
    if stem.starts_with("Npc_") { return "Npc"; }
    if stem.starts_with("DgnObj_") { return "DgnObj"; }
    if stem.starts_with("FldObj_") { return "FldObj"; }
    if stem.starts_with("Obj_") { return "Obj"; }
    if stem.starts_with("Weapon_") || stem.starts_with("Item_") { return "Item"; }
    if stem.starts_with("Player") { return "Player"; }
    if stem.starts_with("Area") || stem.starts_with("Event") { return "Logic"; }
    "Other"
}

fn actor_title(stem: &str) -> String {
    let trimmed: &str = stem
        .strip_prefix("Enemy_")
        .or_else(|| stem.strip_prefix("Npc_"))
        .or_else(|| stem.strip_prefix("DgnObj_"))
        .or_else(|| stem.strip_prefix("FldObj_"))
        .or_else(|| stem.strip_prefix("Obj_"))
        .unwrap_or(stem);
    trimmed.replace('_', " ")
}

fn list_actor_packs(lib: &Library, only_enemies: bool) -> Vec<(String, Option<usize>)> {
    let mut found: BM<String, Option<usize>> = BM::new();
    if let Ok(files) = lib.fs.list("Pack/Actor") {
        for f in files {
            if let Some(stem) = f.strip_prefix("Pack/Actor/").and_then(|s| s.strip_suffix(".pack.zs"))
                && (!only_enemies || stem.starts_with("Enemy_"))
            {
                found.insert(stem.to_string(), None);
            }
        }
    }
    for (mi, m) in lib.mods.iter().enumerate() {
        let dir: std::path::PathBuf = m.root.join("Pack").join("Actor");
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let nm: String = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = nm.strip_suffix(".pack.zs")
                && (!only_enemies || stem.starts_with("Enemy_"))
            {
                found.insert(stem.to_string(), Some(mi));
            }
        }
    }
    found.into_iter().collect()
}

fn list_standalone_ainb(lib: &Library) -> Vec<(String, &'static str)> {
    let mut found: BM<String, &'static str> = BM::new();
    for (dir, label) in [("Sequence", "Sequence"), ("AI", "AI")] {
        if let Ok(files) = lib.fs.list(dir) {
            for f in files {
                if f.ends_with(".ainb") {
                    found.insert(f, label);
                }
            }
        }
        for m in &lib.mods {
            let root: std::path::PathBuf = m.root.join(dir);
            for e in fs::read_dir(root).into_iter().flatten().flatten() {
                let nm: String = e.file_name().to_string_lossy().into_owned();
                if nm.ends_with(".ainb") {
                    found.insert(format!("{dir}/{nm}"), label);
                }
            }
        }
    }
    found.into_iter().collect()
}

fn read_pack_members(lib: &mut Library, kind: &str, mod_idx: Option<usize>) -> Res<(BM<String, Vec<u8>>, usize, bool)> {
    let rel: String = format!("Pack/Actor/{kind}.pack.zs");
    if let Some(mi) = mod_idx
        && let Some(m) = lib.mods.get(mi).cloned()
        && let Some(raw) = m.read(&rel)?
    {
        let sz: usize = raw.len();
        let data: Vec<u8> = lib.fs.unpack(&raw)?;
        let mut out: BM<String, Vec<u8>> = BM::new();
        for e in sarc::parse(&data)? {
            out.insert(e.name, e.data);
        }
        return Ok((out, sz, true));
    }
    let raw: Vec<u8> = lib.fs.read(&rel)?;
    let sz: usize = raw.len();
    let data: Vec<u8> = lib.fs.unpack(&raw)?;
    let mut out: BM<String, Vec<u8>> = BM::new();
    for e in sarc::parse(&data)? {
        out.insert(e.name, e.data);
    }
    Ok((out, sz, false))
}

pub fn standalone_ainb(lib: &mut Library, rel: &str, mod_idx: Option<usize>) -> Res<Json> {
    if !rel.ends_with(".ainb") || (!rel.starts_with("Sequence/") && !rel.starts_with("AI/") && !rel.starts_with("Logic/")) {
        return Err(Error::Msg(format!("unsupported ainb path {rel}")));
    }
    let bytes: Vec<u8> = if let Some(mi) = mod_idx
        && let Some(m) = lib.mods.get(mi)
        && let Ok(Some(b)) = m.read(rel)
    {
        b
    } else {
        lib.fs.read(rel)?
    };
    let els: Vec<AinbEl> = parse_ainb(&bytes)?;
    let base_dir: &str = rel.split('/').next().unwrap_or("Sequence");
    let key: String = format!("seq:{rel}");
    let (mut rec, _, _) = build_ainb_record(&els, &key, true, base_dir, Some(lib), mod_idx, None, &[], None);
    rec.put("type", "seq".into());
    rec.put("file", rel.into());
    rec.put("title", rel.rsplit('/').next().unwrap_or(rel).trim_end_matches(".ainb").into());
    Ok(rec)
}

pub fn ai_graphs(lib: &mut Library, kind: &str, mod_idx: Option<usize>) -> Res<Json> {
    let eff_mod: Option<usize> = match mod_idx {
        Some(mi) => Some(mi),
        None => None,
    };
    let (members, _, _) = read_pack_members(lib, kind, eff_mod)?;
    let mut graphs: Json = Json::obj();
    for (name, data) in &members {
        if !name.ends_with(".ainb") {
            continue;
        }
        let Ok(els) = parse_ainb(data) else {
            continue;
        };
        let key: String = format!("ai:{kind}:{name}");
        let base_dir: &str = name.split('/').next().unwrap_or("AI");
        let (mut rec, _, _) = build_ainb_record(&els, &key, true, base_dir, Some(lib), eff_mod, None, &[], None);
        rec.put("type", "ai".into());
        rec.put("kind", kind.into());
        rec.put("file", name.as_str().into());
        rec.put("title", name.strip_prefix("AI/").unwrap_or(name).into());
        graphs.put(name, rec);
    }
    Ok(Json::obj().with("kind", kind.into()).with("graphs", graphs))
}

fn build_pack_record(lib: &mut Library, kind: &str, mod_idx: Option<usize>) -> Res<Json> {
    let rel: String = format!("Pack/Actor/{kind}.pack.zs");
    let has_vanilla: bool = lib.fs.read_opt(&rel).ok().flatten().is_some();
    let custom: bool = mod_idx.is_some() && !has_vanilla;
    let (members, sz, from_mod): (BM<String, Vec<u8>>, usize, bool) = read_pack_members(lib, kind, mod_idx)?;
    let vanilla_members: Option<BM<String, Vec<u8>>> = if from_mod && has_vanilla {
        read_pack_members(lib, kind, None).ok().map(|(m, _, _)| m)
    } else {
        None
    };
    let mut mems: Vec<Json> = Vec::with_capacity(members.len());
    let mut d_changed: i64 = 0;
    let mut d_added: i64 = 0;
    let mut d_removed: i64 = 0;
    for (nm, data) in &members {
        let mut m: Json = Json::obj()
            .with("name", nm.as_str().into())
            .with("type", classify_member(nm).into())
            .with("size", Json::Int(data.len() as i64))
            .with("hash", format!("{:08x}", data.len()).into());
        if let Some(vm) = &vanilla_members {
            match vm.get(nm) {
                None => {
                    m.put("differ", "added".into());
                    d_added += 1;
                }
                Some(old) if old != data => {
                    m.put("differ", "changed".into());
                    d_changed += 1;
                }
                _ => {}
            }
        }
        if nm.ends_with(".ainb") {
            m.put("graph", format!("ai:{kind}:{nm}").into());
        } else if nm.ends_with(".bgyml") && from_mod
            && let Ok(parsed) = Byml::view(data)
        {
            let mut flat: BM<String, Json> = BM::new();
            flatten_node(&parsed, "", &mut flat);
            if !flat.is_empty() {
                let mut fo: Json = Json::obj();
                for (fk, fv) in flat {
                    fo.put(&fk, fv);
                }
                m.put("fields", fo);
            }
        }
        mems.push(m);
    }
    if let Some(vm) = &vanilla_members {
        for (nm, old) in vm {
            if !members.contains_key(nm) {
                d_removed += 1;
                mems.push(
                    Json::obj()
                        .with("name", nm.as_str().into())
                        .with("type", classify_member(nm).into())
                        .with("size", Json::Int(old.len() as i64))
                        .with("hash", format!("{:08x}", old.len()).into())
                        .with("differ", "removed".into()),
                );
            }
        }
    }
    let differs: Json = if d_changed + d_added + d_removed > 0 {
        Json::obj()
            .with("changed", Json::Int(d_changed))
            .with("added", Json::Int(d_added))
            .with("removed", Json::Int(d_removed))
    } else {
        Json::Null
    };
    let cat: &'static str = actor_category(kind);
    Ok(Json::obj()
        .with("key", kind.into())
        .with("type", "kind".into())
        .with("kind", kind.into())
        .with("category", cat.into())
        .with("title", actor_title(kind).into())
        .with("custom", custom.into())
        .with("goal", (cat == "Enemy").into())
        .with("goal_tag", if custom { "custom copy in mod" } else { cat }.into())
        .with("in_build", true.into())
        .with("pack", Json::obj().with("path", rel.into()).with("bytes", Json::Int(sz as i64)).with("source", if from_mod { "mod" } else { "game" }.into()))
        .with("members", Json::Arr(mems))
        .with("refs", Json::Arr(Vec::new()))
        .with("external", Json::Arr(Vec::new()))
        .with("differs", differs))
}

pub fn pack_one(lib: &mut Library, kind: &str) -> Res<Json> {
    let mod_idx: Option<usize> = lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i);
    let mod_name: String = lib.mods.first().map(|m| m.name.clone()).unwrap_or_default();
    let rec: Json = build_pack_record(lib, kind, mod_idx)?;
    Ok(Json::obj().with("mod", mod_name.into()).with("kind", rec))
}

pub fn kinds(lib: &mut Library) -> Res<Json> {
    let list: Vec<(String, Option<usize>)> = list_actor_packs(lib, true);
    let mut kobj: Json = Json::obj();
    let mod_name: String = lib.mods.first().map(|m| m.name.clone()).unwrap_or_default();
    for (kind, mod_idx) in list {
        if let Ok(rec) = build_pack_record(lib, &kind, mod_idx) {
            kobj.put(&kind, rec);
        }
    }
    Ok(Json::obj().with("mod", mod_name.into()).with("kinds", kobj))
}

pub fn index(lib: &mut Library) -> Res<Json> {
    let mut maps_obj: Json = Json::obj();
    let mut groups: Vec<Json> = Vec::new();
    let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };

    let mut by_area: BM<String, Vec<Def>> = BM::new();
    for d in &lib.defs {
        if !d.variant {
            by_area.entry(d.area.clone()).or_default().push(d.clone());
        }
    }

    for (area, defs) in by_area {
        let mut count: i64 = 0;
        for d in defs {
            let docs: Vec<(String, Node)> = read_banc_docs(lib, &d, active_mod);
            let mut all_actors: HM<u64, String> = HM::new();
            for (_, doc) in &docs {
                for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                    if let (Some(h), Some(gy)) = (hash_of(a), a.get("Gyaml").and_then(Node::as_str)) {
                        all_actors.insert(h, gy.to_string());
                    }
                }
            }
            for (rel, doc) in &docs {
                let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
                for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                    let Some(logic) = g.get("Logic").and_then(Node::as_str) else {
                        continue;
                    };
                    let gh: u64 = hash_of(g).unwrap_or(0);
                    let key: String = format!("{file_stem}#{gh}");
                    let mut enemies: BM<String, i64> = BM::new();
                    for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
                        let rh: Option<u64> = match r.get("Reference") {
                            Some(Node::U64(h)) => Some(*h),
                            Some(Node::I64(h)) => Some(*h as u64),
                            _ => None,
                        };
                        if let Some(h) = rh
                            && let Some(gy) = all_actors.get(&h)
                            && gy.starts_with("Enemy_")
                        {
                            *enemies.entry(gy.clone()).or_insert(0) += 1;
                        }
                    }
                    let mut eobj: Json = Json::obj();
                    for (ek, ec) in enemies {
                        eobj.put(&ek, Json::Int(ec));
                    }
                    let stem: &str = logic.rsplit('/').next().unwrap_or(logic).trim_end_matches(".ain").trim_end_matches(".ainb");
                    groups.push(
                        Json::obj()
                            .with("key", key.as_str().into())
                            .with("type", "map".into())
                            .with("title", key.as_str().into())
                            .with("map", area.as_str().into())
                            .with("scene", d.base.as_str().into())
                            .with("file", file_stem.as_str().into())
                            .with("logic", stem.into())
                            .with("room", room_of(g))
                            .with("counts", Json::obj())
                            .with("classes", Json::obj())
                            .with("gates", Json::Arr(Vec::new()))
                            .with("verdicts", Json::Arr(Vec::new()))
                            .with("enemies", eobj),
                    );
                    count += 1;
                }
            }
        }
        if count > 0 {
            maps_obj.put(&area, Json::obj().with("file", format!("{area}.json").into()).with("groups", Json::Int(count)).with("bytes", Json::Int(0)));
        }
    }

    for (kind, mod_idx) in list_actor_packs(lib, false) {
        let custom: bool = mod_idx.is_some() && lib.fs.read_opt(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_none();
        let cat: &'static str = actor_category(&kind);
        groups.push(
            Json::obj()
                .with("key", kind.as_str().into())
                .with("type", "kind".into())
                .with("category", cat.into())
                .with("title", actor_title(&kind).into())
                .with("kind", kind.as_str().into())
                .with("custom", custom.into())
                .with("differs", if mod_idx.is_some() { Json::obj().with("changed", Json::Int(1)) } else { Json::Null })
                .with("classes", Json::obj()),
        );
    }

    for (rel, folder) in list_standalone_ainb(lib) {
        let key: String = format!("seq:{rel}");
        let title: &str = rel.rsplit('/').next().unwrap_or(&rel).trim_end_matches(".ainb");
        groups.push(
            Json::obj()
                .with("key", key.as_str().into())
                .with("type", "seq".into())
                .with("folder", folder.into())
                .with("file", rel.as_str().into())
                .with("title", title.into())
                .with("classes", Json::obj()),
        );
    }

    for (stem, mod_idx) in crate::eventflow::list_eventflows(lib) {
        let key: String = format!("evflow:{stem}");
        groups.push(
            Json::obj()
                .with("key", key.as_str().into())
                .with("type", "evflow".into())
                .with("file", stem.as_str().into())
                .with("title", stem.as_str().into())
                .with("differs", if mod_idx.is_some() { Json::obj().with("changed", Json::Int(1)) } else { Json::Null })
                .with("classes", Json::obj()),
        );
    }

    let has_mod: bool = !lib.mods.is_empty();
    let mod_name: String = lib.mods.first().map(|m| m.name.clone()).unwrap_or_default();
    Ok(Json::obj()
        .with("schema", "live from romfs via ootrr-devtools".into())
        .with("has_mod", has_mod.into())
        .with("mod_name", mod_name.into())
        .with("maps", maps_obj)
        .with("groups", Json::Arr(groups)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_ainb_types_and_short_ops_map_cleanly() {
        assert_eq!(ainb_type_name(2), Some("Sequential"));
        assert_eq!(ainb_type_name(3), Some("Simultaneous"));
        assert_eq!(ainb_type_name(7), Some("BoolSelector"));
        assert_eq!(ainb_type_name(500), Some("SplitTiming"));
        assert_eq!(short_op("OperateANDFixInputTrue"), Some("AND"));
        assert_eq!(short_op("OperateOR"), Some("OR"));
        assert_eq!(short_op("OperateInvertBool"), Some("InvertBool"));
        assert_eq!(short_op("HoldActorObserver"), None);
    }

    #[test]
    fn actor_categories_and_titles_classify_packs() {
        assert_eq!(actor_category("Enemy_Lizalfos_Junior"), "Enemy");
        assert_eq!(actor_category("Npc_Zelda_Child"), "Npc");
        assert_eq!(actor_category("DgnObj_Shutter"), "DgnObj");
        assert_eq!(actor_category("Obj_TBox_Dungeon_Wood"), "Obj");
        assert_eq!(actor_title("Obj_TBox_Dungeon_Wood"), "TBox Dungeon Wood");
    }

    #[test]
    fn non_ainb_bytes_are_rejected() {
        assert!(parse_ainb(b"not ainb").is_err());
    }
}
