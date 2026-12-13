use std::collections::HashMap as Map;

use ootrr_core::error::{Error, Res};

use crate::bin::{be32_at, slice, u32_at};

#[derive(Clone, Debug, Default)]
struct Type {
    name: String,
    parent: usize,
    members: Vec<(String, usize)>,
}

pub struct Tag {
    pub items: Vec<(usize, usize, usize)>,
    types: Vec<Type>,
}

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
    e: usize,
}

impl Rd<'_> {
    fn v(&mut self) -> Res<usize> {
        let end = || Error::Format("tag file: a number runs past its section");
        if self.o >= self.e {
            return Err(end());
        }
        let b0: u8 = self.b[self.o];
        let (n, mask): (usize, u64) = match b0 {
            x if x & 0x80 == 0 => (1, 0x7f),
            x if x >> 6 == 2 => (2, 0x3fff),
            x if x >> 5 == 6 => (3, 0x1f_ffff),
            x if x >> 3 == 0x1c => (4, 0x7ff_ffff),
            x if x >> 3 == 0x1d => (5, 0x7_ffff_ffff),
            x if x >> 3 == 0x1e => (8, 0x7ff_ffff_ffff_ffff),
            _ => return Err(Error::Format("tag file: unknown number prefix")),
        };
        if self.o + n > self.e {
            return Err(end());
        }
        let x: u64 = self.b[self.o..self.o + n].iter().fold(0u64, |x, c| (x << 8) | *c as u64);
        self.o += n;
        usize::try_from(x & mask).map_err(|_| Error::Format("tag file: a number is too large"))
    }
}

type Sec = ([u8; 4], usize, usize);

fn sections(b: &[u8], mut o: usize, end: usize, depth: usize, out: &mut Vec<Sec>) -> Res<()> {
    if depth > 16 {
        return Err(Error::Format("tag file: sections nested too deep"));
    }
    while o + 8 <= end {
        let h: u32 = be32_at(b, o)?;
        let n: usize = (h & 0x3fff_ffff) as usize;
        if n < 8 || o + n > end {
            return Err(Error::Format("tag file: a section has a bad size"));
        }
        out.push(([b[o + 4], b[o + 5], b[o + 6], b[o + 7]], o + 8, o + n));
        if h & 0x4000_0000 == 0 {
            sections(b, o + 8, o + n, depth + 1, out)?;
        }
        o += n;
    }
    Ok(())
}

fn strings(b: &[u8]) -> Vec<String> {
    b.split(|c| *c == 0).map(|s| String::from_utf8_lossy(s).to_string()).collect()
}

fn pick(v: &[String], i: usize) -> Res<String> {
    v.get(i).cloned().ok_or(Error::Format("tag file: a name is missing"))
}

fn types(b: &[u8], sec: &dyn Fn(&[u8; 4]) -> Res<(usize, usize)>) -> Res<Vec<Type>> {
    let (o, e): (usize, usize) = sec(b"TST1")?;
    let tst: Vec<String> = strings(&b[o..e]);
    let (o, e): (usize, usize) = sec(b"FST1")?;
    let fst: Vec<String> = strings(&b[o..e]);
    let (o, e): (usize, usize) = sec(b"TNA1")?;
    let mut r: Rd = Rd { b, o, e };
    let n: usize = r.v()?;
    let mut out: Vec<Type> = vec![Type::default()];
    for _ in 1..n {
        let name: String = pick(&tst, r.v()?)?;
        for _ in 0..r.v()? {
            r.v()?;
            r.v()?;
        }
        out.push(Type { name, ..Type::default() });
    }
    let (o, e): (usize, usize) = sec(b"TBDY")?;
    let mut r: Rd = Rd { b, o, e };
    while r.o < r.e {
        let i: usize = r.v()?;
        if i == 0 {
            continue;
        }
        let parent: usize = r.v()?;
        let mut members: Vec<(String, usize)> = Vec::new();
        let fl: usize = r.v()?;
        for (bit, n) in [(1, 1), (2, 1), (4, 1), (8, 2), (0x10, 1)] {
            for _ in 0..if fl & bit != 0 { n } else { 0 } {
                r.v()?;
            }
        }
        if fl & 0x20 != 0 {
            for _ in 0..r.v()? & 0xffff {
                let name: String = pick(&fst, r.v()?)?;
                if r.v()? & 0x80 != 0 {
                    r.v()?;
                }
                let at: usize = r.v()?;
                r.v()?;
                members.push((name, at));
            }
        }
        if fl & 0x40 != 0 {
            for _ in 0..r.v()? {
                r.v()?;
                r.v()?;
            }
        }
        if fl & 0x80 != 0 {
            r.v()?;
        }
        let t: &mut Type = out.get_mut(i).ok_or(Error::Format("tag file: a body has no type"))?;
        t.parent = parent;
        t.members = members;
    }
    Ok(out)
}

impl Tag {
    pub fn parse(b: &[u8], start: usize) -> Res<Tag> {
        if slice(b, start + 4, 4)? != b"TAG0" {
            return Err(Error::Format("tag file: no TAG0"));
        }
        let end: usize = start + (be32_at(b, start)? & 0x3fff_ffff) as usize;
        if end > b.len() {
            return Err(Error::Format("tag file: longer than the file"));
        }
        let mut secs: Vec<Sec> = Vec::new();
        sections(b, start, end, 0, &mut secs)?;
        let sec = |t: &[u8; 4]| -> Res<(usize, usize)> {
            secs.iter().find(|s| &s.0 == t).map(|s| (s.1, s.2)).ok_or_else(|| Error::Msg(format!("tag file: no {} section", String::from_utf8_lossy(t))))
        };
        let data: usize = sec(b"DATA")?.0;
        let types: Vec<Type> = types(b, &sec)?;
        let (s, e): (usize, usize) = sec(b"ITEM")?;
        let mut items: Vec<(usize, usize, usize)> = Vec::with_capacity((e - s) / 12);
        for i in 0..(e - s) / 12 {
            let o: usize = s + 12 * i;
            items.push(((u32_at(b, o)? & 0xff_ffff) as usize, data + u32_at(b, o + 4)? as usize, u32_at(b, o + 8)? as usize));
        }
        Ok(Tag { items, types })
    }

    pub fn type_name(&self, i: usize) -> &str {
        self.types.get(i).map(|t| t.name.as_str()).unwrap_or("")
    }

    pub fn member(&self, class: &str, field: &str) -> Option<usize> {
        for (i, t) in self.types.iter().enumerate() {
            if t.name != class {
                continue;
            }
            let mut at: usize = i;
            for _ in 0..32 {
                if at == 0 || at >= self.types.len() {
                    break;
                }
                if let Some(m) = self.types[at].members.iter().find(|m| m.0 == field) {
                    return Some(m.1);
                }
                at = self.types[at].parent;
            }
        }
        None
    }

    pub fn shapes(&self) -> Map<usize, &str> {
        self.items
            .iter()
            .filter(|i| i.0 != 0)
            .map(|i| (i.1, self.type_name(i.0)))
            .filter(|k| k.1.contains("Shape") && !k.1.contains("::"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sec(tag: &[u8; 4], body: &[u8], leaf: bool) -> Vec<u8> {
        let n: u32 = body.len() as u32 + 8;
        let h: u32 = if leaf { n | 0x4000_0000 } else { n };
        [h.to_be_bytes().to_vec(), tag.to_vec(), body.to_vec()].concat()
    }

    fn small() -> Vec<u8> {
        let kids: Vec<u8> = [
            sec(b"DATA", &[7; 8], true),
            sec(b"TST1", b"hknpBase\0hknpMeshShape", true),
            sec(b"FST1", b"scale\0", true),
            sec(b"TNA1", &[3, 0, 0, 1, 0], true),
            sec(b"TBDY", &[1, 0, 0x20, 1, 0, 0, 40, 0, 2, 1, 0], true),
            sec(b"ITEM", &[[0u8; 12], [2, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0]].concat(), true),
        ]
        .concat();
        sec(b"TAG0", &kids, false)
    }

    #[test]
    fn items_shapes_and_inherited_members_are_found() {
        let b: Vec<u8> = small();
        let t: Tag = Tag::parse(&b, 0).unwrap();
        assert_eq!(t.items.len(), 2);
        assert_eq!(t.items[1], (2, 8 + 8 + 4, 1));
        assert_eq!(t.member("hknpMeshShape", "scale"), Some(40));
        assert_eq!(t.member("hknpMeshShape", "other"), None);
        assert_eq!(t.shapes().get(&20), Some(&"hknpMeshShape"));
    }

    #[test]
    fn a_cut_file_is_an_error() {
        let b: Vec<u8> = small();
        for n in 0..b.len() {
            assert!(Tag::parse(&b[..n], 0).is_err(), "{n}");
        }
    }
}
