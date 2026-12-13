use std::collections::BTreeMap as BM;
use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SETTING: &str = "winter_hyrule";
pub const NUM: u16 = 1225;
pub const LABEL: &str = "Winter Hyrule";
pub const TIP: &str = "Hyrule Field, Kakariko, the Graveyard and Zora's River turn wintry: icy grass and moss, snowy ground, icy rocks, snowy trees and frozen plants, with snow falling. The snowfall is untested in game.";

pub struct Area {
    pub scene: &'static str,
    pub maps: &'static [&'static str],
    pub terrain: &'static str,
}

pub const AREAS: [Area; 4] = [
    Area { scene: "HyruleField", maps: &["HyruleField_Adult", "HyruleField_Child"], terrain: "HyruleField_02" },
    Area { scene: "KakarikoVillage", maps: &["KakarikoVillage_Adult", "KakarikoVillage_Adult_Alternative", "KakarikoVillage_Child"], terrain: "KakarikoVillage_01" },
    Area { scene: "Graveyard", maps: &["Graveyard_Adult", "Graveyard_Child"], terrain: "Graveyard_01" },
    Area { scene: "ZoraRiver", maps: &["ZoraRiver_Adult", "ZoraRiver_Child"], terrain: "ZoraRiver" },
];

pub struct Swap {
    pub layer: &'static str,
    pub list: &'static str,
    pub key: &'static str,
    pub to: &'static str,
}

pub const SWAPS: [Swap; 5] = [
    Swap { layer: "Turf", list: "Foliage/ResTurfList/Default.game__foliage__ResTurfList.bgyml", key: "TurfList", to: "/Icy.game__foliage__ResTurf.gyml" },
    Swap { layer: "Moss", list: "Foliage/ResMossList/Default.game__foliage__ResMossList.bgyml", key: "MossList", to: "/IcyMoss.game__foliage__ResMoss.gyml" },
    Swap { layer: "Stone", list: "Foliage/ResStoneList/Default.game__foliage__ResStoneList.bgyml", key: "StoneList", to: "/Stone_IceCavern_A.game__foliage__ResStone.gyml" },
    Swap { layer: "Forest", list: "Foliage/ResForestList/Default.game__foliage__ResForestList.bgyml", key: "ForestList", to: "/ZoraFountain_ConiferTree_A.game__foliage__ResForest.gyml" },
    Swap { layer: "Undergrowth4", list: "Foliage/ResShootLeafUndergrowthList/Default4Leaf.game__foliage__ResShootLeafUndergrowthList.bgyml", key: "ShootLeafList", to: "/FoliageUndergrowth_14.game__foliage__ResShootLeafUndergrowth.gyml" },
];

pub const SNOW_MATERIAL: u8 = 44;
const NO_MATERIAL: u8 = 127;

pub const SNOW_FROM: &str = "Banc/ZoraFountain/ZoraFountain_Adult_Static.bcett.byml.zs";
pub const SNOW_GYAML: &str = "EftLoc_CameraEnvSnowEffect";
pub const SNOW_HASH: u64 = 0x5749_4E54_4552_0000;
pub const STEP: f32 = 100.0;
pub const SEAM: f32 = 4.0;
pub const BUSY: usize = 3;
pub const BELOW: f32 = 60.0;
pub const ABOVE: f32 = 100.0;

const FLNT_VERSION: u32 = 4;
const FLNT_HEAD: usize = 0x20;
const FLNT_ROW: usize = 12;
const FLNT_KIND: usize = 5;

const TARB: &[u8; 4] = b"TARB";
const TARB_HEAD: usize = 0x14;
const MATE_HEAD: usize = 0x34;

fn u32_at(b: &[u8], o: usize) -> Res<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or(Error::Format("winter: a file ends early"))
}

pub fn layer_path(scene: &str, map: &str, layer: &str) -> String {
    format!("Foliage/Placement/Scene/{scene}/{map}.{map}.{layer}.flnt.zs")
}

pub fn banc_path(scene: &str, map: &str, part: &str) -> String {
    format!("Banc/{scene}/{map}_{part}.bcett.byml.zs")
}

pub fn index_of(list: &Byml, key: &str, tail: &str) -> Res<u8> {
    let l: &[Node] = list.root.get(key).and_then(|n| n.as_arr()).ok_or(Error::Format("winter: a foliage list has no entries"))?;
    let i: usize = l.iter().position(|n| n.as_str().is_some_and(|s| s.ends_with(tail))).ok_or(Error::Format("winter: a foliage list lacks its icy preset"))?;
    u8::try_from(i).map_err(|_| Error::Format("winter: an icy preset sits past 255"))
}

pub fn icy_foliage(b: &mut [u8], kind: u8) -> Res<usize> {
    if u32_at(b, 0)? != FLNT_VERSION {
        return Err(Error::Format("winter: a foliage file has an unknown version"));
    }
    let cells: usize = u32_at(b, 4)? as usize;
    let table: usize = FLNT_HEAD + 4 * cells;
    let base: usize = table + 4 * (cells + 1);
    let n: usize = u32_at(b, table + 4 * cells)? as usize;
    if b.len() != base + FLNT_ROW * n {
        return Err(Error::Format("winter: a foliage file does not have the expected layout"));
    }
    for i in 0..n {
        b[base + FLNT_ROW * i + FLNT_KIND] = kind;
    }
    Ok(n)
}

pub fn snowy_ground(d: &mut [u8]) -> Res<usize> {
    let n: usize = u32_at(d, MATE_HEAD - 4)? as usize;
    if d.len() != MATE_HEAD + n || n % 8 != 0 {
        return Err(Error::Format("winter: a terrain material map has an unexpected size"));
    }
    let mut out: usize = 0;
    for v in &mut d[MATE_HEAD..MATE_HEAD + n / 2] {
        if *v < NO_MATERIAL {
            *v = SNOW_MATERIAL;
            out += 1;
        }
    }
    Ok(out)
}

pub fn unwrap_tarb(rf: &mut Romfs, b: &[u8]) -> Res<Vec<u8>> {
    if b.len() < TARB_HEAD || &b[..4] != TARB || u16::from_le_bytes([b[10], b[11]]) as usize != TARB_HEAD {
        return Err(Error::Format("winter: a terrain file is not TARB"));
    }
    let size: usize = u32_at(b, 0x0c)? as usize;
    let packed: usize = u32_at(b, 0x10)? as usize;
    if b.len() != TARB_HEAD + packed {
        return Err(Error::Format("winter: a terrain file has the wrong packed size"));
    }
    let d: Vec<u8> = rf.zs.decompress(&b[TARB_HEAD..])?;
    if d.len() != size {
        return Err(Error::Format("winter: a terrain file unpacks to the wrong size"));
    }
    Ok(d)
}

pub fn wrap_tarb(head: &[u8], d: &[u8]) -> Res<Vec<u8>> {
    let z: Vec<u8> = crate::title_logo::compress(d)?;
    let size: u32 = u32::try_from(d.len()).map_err(|_| Error::Format("winter: a terrain file is too large"))?;
    let packed: u32 = u32::try_from(z.len()).map_err(|_| Error::Format("winter: a terrain file is too large"))?;
    let mut out: Vec<u8> = head[..TARB_HEAD].to_vec();
    out[0x0c..0x10].copy_from_slice(&size.to_le_bytes());
    out[0x10..0x14].copy_from_slice(&packed.to_le_bytes());
    out.extend_from_slice(&z);
    Ok(out)
}

fn spots(y: &Byml) -> Vec<[f32; 3]> {
    let Some(l) = y.root.get("Actors").and_then(|n| n.as_arr()) else {
        return Vec::new();
    };
    l.iter()
        .filter_map(|a| match a.get("Translate").and_then(|t| t.as_arr()) {
            Some([Node::F32(x), Node::F32(y), Node::F32(z)]) => Some([*x, *y, *z]),
            _ => None,
        })
        .collect()
}

pub fn snow_grid(ps: &[[f32; 3]]) -> Res<Vec<([f32; 3], [f32; 3])>> {
    let cell = |v: f32| (v / STEP).floor() as i64;
    let mut count: BM<(i64, i64), (usize, f32, f32)> = BM::new();
    for p in ps {
        let e: &mut (usize, f32, f32) = count.entry((cell(p[0]), cell(p[2]))).or_insert((0, f32::MAX, f32::MIN));
        e.0 += 1;
        e.1 = e.1.min(p[1]);
        e.2 = e.2.max(p[1]);
    }
    let busy: Vec<((i64, i64), f32, f32)> = count.iter().filter(|(_, v)| v.0 >= BUSY).map(|(k, v)| (*k, v.1, v.2)).collect();
    if busy.is_empty() {
        return Err(Error::Format("winter: a map has no placed actors to size the snow by"));
    }
    let mut span: BM<(i64, i64), (f32, f32)> = BM::new();
    for ((i, j), lo, hi) in &busy {
        for di in -1..=1 {
            for dj in -1..=1 {
                let e: &mut (f32, f32) = span.entry((i + di, j + dj)).or_insert((f32::MAX, f32::MIN));
                e.0 = e.0.min(*lo);
                e.1 = e.1.max(*hi);
            }
        }
    }
    Ok(span
        .into_iter()
        .map(|((i, j), (lo, hi))| {
            let (lo, hi): (f32, f32) = (lo - BELOW, hi + ABOVE);
            ([STEP * (i as f32 + 0.5), (lo + hi) / 2.0, STEP * (j as f32 + 0.5)], [STEP + SEAM, hi - lo, STEP + SEAM])
        })
        .collect())
}

pub fn snow_actor(from: &Byml) -> Res<Node> {
    let l: &[Node] = from.root.get("Actors").and_then(|n| n.as_arr()).ok_or(Error::Format("winter: the fountain map has no actors"))?;
    let a: &Node = l.iter().find(|a| a.get("Gyaml").and_then(|g| g.as_str()) == Some(SNOW_GYAML)).ok_or(Error::Format("winter: the fountain map has no snowfall"))?;
    let mut out: Node = a.clone();
    out.remove("Rotate");
    Ok(out)
}

pub fn add_snow(raw: &[u8], a: &Node, grid: &[([f32; 3], [f32; 3])], first: u64) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let l: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|n| n.as_arr_mut()).ok_or(Error::Format("winter: a map has no actors"))?;
    let end: u64 = first + grid.len() as u64;
    if l.iter().any(|x| matches!(x.get("Hash"), Some(Node::U64(h)) if (first..end).contains(h))) {
        return Err(Error::Format("winter: a map already holds a snowfall hash"));
    }
    for (i, (at, size)) in grid.iter().enumerate() {
        let h: u64 = first + i as u64;
        let mut s: Node = a.clone();
        s.set("Hash", Node::U64(h));
        s.set("Phive", Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))]));
        s.set("SRTHash", Node::U32(h as u32));
        s.set("Translate", Node::Arr(at.iter().map(|v| Node::F32(*v)).collect()));
        s.set("Scale", Node::Arr(size.iter().map(|v| Node::F32(*v)).collect()));
        l.push(s);
    }
    y.write()
}

fn foliage(rf: &mut Romfs, more: &mut Vec<Out>, path: &str, kind: u8) -> Res<()> {
    let mut b: Vec<u8> = rf.read_zs(path)?;
    icy_foliage(&mut b, kind)?;
    let n: usize = b.len();
    more.push(Out { path: path.to_string(), z: crate::title_logo::compress(&b)?, old: n, new: n });
    Ok(())
}

fn ground(rf: &mut Romfs, more: &mut Vec<Out>, terrain: &str) -> Res<()> {
    let mut maps: Vec<String> = rf.list(&format!("TerrainArc/{terrain}"))?;
    maps.retain(|f| f.ends_with(".mate"));
    if maps.is_empty() {
        return Err(Error::Msg(format!("winter: {terrain} has no terrain material maps")));
    }
    for p in maps {
        let b: Vec<u8> = rf.read(&p)?;
        let mut d: Vec<u8> = unwrap_tarb(rf, &b)?;
        snowy_ground(&mut d)?;
        let n: usize = d.len();
        more.push(Out { path: p, z: wrap_tarb(&b, &d)?, old: n, new: n });
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    let mut kinds: Vec<u8> = Vec::with_capacity(SWAPS.len());
    for w in &SWAPS {
        kinds.push(index_of(&Byml::parse(&rf.read(w.list)?)?, w.key, w.to)?);
    }
    let a: Node = snow_actor(&Byml::parse(&rf.read_zs(SNOW_FROM)?)?)?;
    let mut first: u64 = SNOW_HASH;
    for area in &AREAS {
        for m in area.maps {
            for (w, k) in SWAPS.iter().zip(&kinds) {
                let p: String = layer_path(area.scene, m, w.layer);
                if rf.has(&p)? {
                    foliage(rf, more, &p, *k)?;
                }
            }
            let grid: Vec<([f32; 3], [f32; 3])> = snow_grid(&spots(&Byml::parse(&rf.read_zs(&banc_path(area.scene, m, "Static"))?)?))?;
            let start: u64 = first;
            crate::staging::edit_staged(rf, more, work, &banc_path(area.scene, m, "Dynamic"), true, |r| add_snow(r, &a, &grid, start))?;
            first += grid.len() as u64;
        }
        ground(rf, more, area.terrain)?;
    }
    Ok(())
}
