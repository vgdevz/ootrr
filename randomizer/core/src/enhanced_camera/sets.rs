use std::collections::BTreeSet as BS;

use crate::difficulty::lottery::{find, Doc, Slot};
use crate::error::{Error, Res};

pub const PACK: &str = "Pack/Actor/PlayerCamera.pack.zs";
pub const FILE: &str = "Camera/PlayerCamera.game__camera__PlayerCameraAIParam.bgyml";
pub const PARAMS: &str = "Params";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum V {
    F(f32),
    B(bool),
    Scale(f32),
}

const ARR: u8 = 0xC0;
const MAP: u8 = 0xC1;
const KEYS: u8 = 0xC2;
const HASH: u8 = 0x20;
const F32: u8 = 0xD2;
const BOOL: u8 = 0xD0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub name: &'static str,
    pub base: &'static str,
    pub keys: &'static [(&'static str, V)],
}

fn bad() -> Error {
    Error::Format("camera sets: the camera table is not the layout this edit reads")
}

fn u32_at(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or_else(bad)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn put(b: &mut [u8], o: usize, v: u32) -> Res<()> {
    b.get_mut(o..o + 4).ok_or_else(bad)?.copy_from_slice(&v.to_le_bytes());
    Ok(())
}

fn pad(b: &mut Vec<u8>) {
    while b.len() % 4 != 0 {
        b.push(0);
    }
}

fn containers(b: &[u8], root: usize) -> Res<Vec<(u8, usize)>> {
    let mut seen: BS<usize> = BS::new();
    let mut out: Vec<(u8, usize)> = Vec::new();
    let mut todo: Vec<(u8, usize)> = vec![(*b.get(root).ok_or_else(bad)?, root)];
    while let Some((ty, o)) = todo.pop() {
        if !seen.insert(o) {
            continue;
        }
        if b.get(o) != Some(&ty) {
            return Err(bad());
        }
        let n: usize = (u32_at(b, o)? >> 8) as usize;
        let mut kids: Vec<(u8, u32)> = Vec::new();
        match ty {
            MAP => {
                for i in 0..n {
                    let w: u32 = u32_at(b, o + 4 + 8 * i)?;
                    kids.push(((w >> 24) as u8, u32_at(b, o + 8 + 8 * i)?));
                }
            }
            ARR => {
                let vo: usize = (o + 4 + n + 3) & !3;
                for i in 0..n {
                    kids.push((*b.get(o + 4 + i).ok_or_else(bad)?, u32_at(b, vo + 4 * i)?));
                }
            }
            HASH => {
                for i in 0..n {
                    kids.push((*b.get(o + 4 + 8 * n + i).ok_or_else(bad)?, u32_at(b, o + 8 + 8 * i)?));
                }
            }
            _ => return Err(Error::Msg(format!("camera sets: container kind {ty:02x} at {o} is not one this edit reads"))),
        }
        for (t, v) in kids {
            match t {
                ARR | MAP | HASH => todo.push((t, v as usize)),
                0x21..=0x2F | 0xC3..=0xCF => return Err(Error::Msg(format!("camera sets: container kind {t:02x} is not one this edit reads"))),
                _ => {}
            }
        }
        out.push((ty, o));
    }
    out.sort_by_key(|c| c.1);
    Ok(out)
}

fn entries(d: &Doc, base: Slot, set: &Set) -> Res<Vec<(String, u8, u32)>> {
    let m: Vec<(String, Slot)> = d.map(base)?;
    let mut out: Vec<(String, u8, u32)> = m.iter().map(|(k, s)| (k.clone(), s.ty, s.val)).collect();
    for (k, v) in set.keys {
        let e: &mut (String, u8, u32) = out.iter_mut().find(|e| e.0 == *k).ok_or_else(|| Error::Msg(format!("camera sets: {} has no {k}", set.base)))?;
        let (ty, bits): (u8, u32) = match v {
            V::F(x) => (F32, x.to_bits()),
            V::B(x) => (BOOL, *x as u32),
            V::Scale(x) => (F32, (f32::from_bits(e.2) * x).to_bits()),
        };
        if e.1 != ty {
            return Err(Error::Msg(format!("camera sets: {} {k} is not the expected kind", set.base)));
        }
        e.2 = bits;
    }
    Ok(out)
}

pub fn add(raw: &[u8], sets: &[Set]) -> Res<Vec<u8>> {
    let d: Doc = Doc::open(raw)?;
    let top: Vec<(String, Slot)> = d.map(d.root()?)?;
    let params: Slot = find(&top, PARAMS).filter(|s| s.ty == MAP).ok_or(Error::Format("camera sets: the camera table has no parameter sets"))?;
    let named: Vec<(String, Slot)> = d.map(params)?;
    let mut built: Vec<(&str, Vec<(String, u8, u32)>)> = Vec::new();
    for s in sets {
        if find(&named, s.name).is_some() || built.iter().any(|b| b.0 == s.name) {
            return Err(Error::Msg(format!("camera sets: the camera table already has a {} set", s.name)));
        }
        let base: Slot = find(&named, s.base).filter(|x| x.ty == MAP).ok_or_else(|| Error::Msg(format!("camera sets: the camera table has no {} set", s.base)))?;
        built.push((s.name, entries(&d, base, s)?));
    }
    let all: Vec<String> = keys_of(raw)?;
    if !all.windows(2).all(|w| w[0] < w[1]) {
        return Err(bad());
    }
    let idx = |k: &str| -> Res<u32> {
        all.binary_search_by(|x| x.as_str().cmp(k)).map(|i| i as u32).map_err(|_| Error::Msg(format!("camera sets: {k} is not a key of the camera table, a new set takes the name of an existing key")))
    };
    containers(raw, u32_at(raw, 12)? as usize)?;
    let mut out: Vec<u8> = raw.to_vec();
    pad(&mut out);
    let mut rows: Vec<(u32, u8, u32)> = Vec::new();
    for (k, s) in &named {
        rows.push((idx(k)?, s.ty, s.val));
    }
    for (name, es) in &built {
        let at: u32 = out.len() as u32;
        out.extend_from_slice(&((MAP as u32) | ((es.len() as u32) << 8)).to_le_bytes());
        for (k, ty, v) in es {
            out.extend_from_slice(&(idx(k)? | ((*ty as u32) << 24)).to_le_bytes());
            out.extend_from_slice(&v.to_le_bytes());
        }
        rows.push((idx(name)?, MAP, at));
    }
    rows.sort_by_key(|r| r.0);
    let at: u32 = out.len() as u32;
    out.extend_from_slice(&((MAP as u32) | ((rows.len() as u32) << 8)).to_le_bytes());
    for (k, ty, v) in &rows {
        out.extend_from_slice(&(k | ((*ty as u32) << 24)).to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    put(&mut out, params.at, at)?;
    Ok(out)
}

pub fn names(raw: &[u8]) -> Res<Vec<String>> {
    let d: Doc = Doc::open(raw)?;
    let top: Vec<(String, Slot)> = d.map(d.root()?)?;
    let params: Slot = find(&top, PARAMS).filter(|s| s.ty == MAP).ok_or(Error::Format("camera sets: the camera table has no parameter sets"))?;
    Ok(d.map(params)?.into_iter().filter(|e| e.1.ty == MAP).map(|e| e.0).collect())
}

pub fn values_in(raw: &[u8], set: &str) -> Res<Vec<(String, u8, u32)>> {
    let d: Doc = Doc::open(raw)?;
    let top: Vec<(String, Slot)> = d.map(d.root()?)?;
    let params: Slot = find(&top, PARAMS).filter(|s| s.ty == MAP).ok_or(Error::Format("camera sets: the camera table has no parameter sets"))?;
    let named: Vec<(String, Slot)> = d.map(params)?;
    let s: Slot = find(&named, set).filter(|x| x.ty == MAP).ok_or_else(|| Error::Msg(format!("camera sets: the camera table has no {set} set")))?;
    Ok(d.map(s)?.into_iter().map(|(k, x)| (k, x.ty, x.val)).collect())
}

pub fn keys_of(raw: &[u8]) -> Res<Vec<String>> {
    let o: usize = u32_at(raw, 4)? as usize;
    if raw.get(o) != Some(&KEYS) {
        return Err(bad());
    }
    let n: usize = (u32_at(raw, o)? >> 8) as usize;
    let mut out: Vec<String> = Vec::new();
    for i in 0..n {
        let a: usize = o + u32_at(raw, o + 4 + 4 * i)? as usize;
        let tail: &[u8] = raw.get(a..).ok_or_else(bad)?;
        let z: usize = tail.iter().position(|c| *c == 0).ok_or_else(bad)?;
        out.push(String::from_utf8_lossy(&tail[..z]).to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            return None;
        }
        Romfs::open(&p).ok()
    }

    fn table(rf: &mut Romfs) -> Vec<u8> {
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(PACK).unwrap()).unwrap();
        sarc::get(&es, FILE).unwrap().data.clone()
    }

    #[derive(Debug, PartialEq)]
    enum T {
        Leaf(u8, u32),
        Str(String),
        Map(Vec<(String, T)>),
        Arr(Vec<T>),
        Hash(Vec<(u32, T)>),
    }

    fn tree(d: &Doc, s: Slot) -> T {
        match s.ty {
            MAP => T::Map(d.map(s).unwrap().into_iter().map(|(k, x)| (k, tree(d, x))).collect()),
            ARR => T::Arr(d.arr(s).unwrap().into_iter().map(|x| tree(d, x)).collect()),
            HASH => T::Hash(d.hash(s).unwrap().into_iter().map(|(h, x)| (h, tree(d, x))).collect()),
            0xA0 => T::Str(d.text(s).unwrap().to_string()),
            t => T::Leaf(t, s.val),
        }
    }

    const ONE: [Set; 2] = [Set { name: "Near", base: "Normal", keys: &[("Lat", V::F(55.0)), ("IsCameraResetTrigOnly", V::B(true))] }, Set { name: "Gyro", base: "Normal_Child", keys: &[] }];

    #[test]
    fn the_old_bytes_are_kept_but_for_the_params_pointer_and_the_new_nodes_follow_them() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS and OOTRR_TESTS=difficulty");
            return;
        };
        let raw: Vec<u8> = table(&mut rf);
        let k: Vec<String> = keys_of(&raw).unwrap();
        assert!(k.windows(2).all(|w| w[0] < w[1]), "the game sorts its key table");
        let out: Vec<u8> = add(&raw, &ONE).unwrap();
        assert_eq!(keys_of(&out).unwrap(), k, "the key table is the game's own");
        let d: Doc = Doc::open(&raw).unwrap();
        let top: Vec<(String, Slot)> = d.map(d.root().unwrap()).unwrap();
        let params: Slot = find(&top, PARAMS).unwrap();
        let at: usize = params.at;
        let changed: Vec<usize> = (0..raw.len()).filter(|i| raw[*i] != out[*i]).collect();
        assert!(changed.iter().all(|i| (at..at + 4).contains(i)), "{changed:?}");
        assert!(!changed.is_empty());
        let p: Vec<(String, Slot)> = d.map(params).unwrap();
        let size = |n: &str| -> usize { 4 + 8 * d.map(find(&p, n).unwrap()).unwrap().len() };
        assert_eq!(out.len(), raw.len() + size("Normal") + size("Normal_Child") + 4 + 8 * 101);
        assert!(add(&raw, &[Set { name: "OotrrNotAKey", base: "Normal", keys: &[] }]).is_err(), "a name that is not a key is refused");
    }

    #[test]
    fn added_sets_read_as_copies_of_their_base_and_every_old_value_reads_the_same() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS and OOTRR_TESTS=difficulty");
            return;
        };
        let raw: Vec<u8> = table(&mut rf);
        let out: Vec<u8> = add(&raw, &ONE).unwrap();
        let (a, b): (Doc, Doc) = (Doc::open(&raw).unwrap(), Doc::open(&out).unwrap());
        let T::Map(mut want) = tree(&a, a.root().unwrap()) else { panic!() };
        let T::Map(got) = tree(&b, b.root().unwrap()) else { panic!() };
        let top: Vec<(String, Slot)> = a.map(a.root().unwrap()).unwrap();
        let p: Vec<(String, Slot)> = a.map(find(&top, PARAMS).unwrap()).unwrap();
        let normal: T = tree(&a, find(&p, "Normal").unwrap());
        let child: T = tree(&a, find(&p, "Normal_Child").unwrap());
        let T::Map(mut test) = normal else { panic!() };
        for e in test.iter_mut() {
            if e.0 == "Lat" {
                e.1 = T::Leaf(F32, 55f32.to_bits());
            }
            if e.0 == "IsCameraResetTrigOnly" {
                e.1 = T::Leaf(BOOL, 1);
            }
        }
        let params: &mut (String, T) = want.iter_mut().find(|e| e.0 == PARAMS).unwrap();
        let T::Map(sets) = &mut params.1 else { panic!() };
        sets.push(("Near".to_string(), T::Map(test)));
        sets.push(("Gyro".to_string(), child));
        sets.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(sets.len(), 101);
        assert_eq!(got, want);
        assert!(add(&out, &ONE).is_err(), "a second patch is refused");
        assert!(add(&raw, &[Set { name: "X", base: "Nope", keys: &[] }]).is_err());
        assert!(add(&raw, &[Set { name: "X", base: "Normal", keys: &[("NoSuchKey", V::F(1.0))] }]).is_err());
        assert!(add(&raw, &[Set { name: "X", base: "Normal", keys: &[("Lat", V::B(true))] }]).is_err());
        assert_eq!(out.len() % 4, 0);
    }

    #[test]
    fn every_map_stays_sorted_by_key_after_the_new_names_are_added() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS and OOTRR_TESTS=difficulty");
            return;
        };
        let out: Vec<u8> = add(&table(&mut rf), &ONE).unwrap();
        let root: usize = u32_at(&out, 12).unwrap() as usize;
        let cs: Vec<(u8, usize)> = containers(&out, root).unwrap();
        let mut maps: usize = 0;
        for (ty, o) in cs {
            if ty != MAP {
                continue;
            }
            let n: usize = (u32_at(&out, o).unwrap() >> 8) as usize;
            let ks: Vec<u32> = (0..n).map(|i| u32_at(&out, o + 4 + 8 * i).unwrap() & 0xFF_FFFF).collect();
            assert!(ks.windows(2).all(|w| w[0] < w[1]), "map at {o}");
            maps += 1;
        }
        eprintln!("maps checked: {maps}");
        assert!(maps > 100);
    }

    #[test]
    fn a_file_that_is_not_a_table_is_refused() {
        assert!(add(b"not a table", &ONE).is_err());
    }
}
