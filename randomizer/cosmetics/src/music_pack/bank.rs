//! `BGM_Static.bars`: the bank that holds a record (AMTA) and a header copy of every BGM stream.
//! A stream plays only if a loaded bank has an entry for its name, so a new song name needs one.
//!
//! Layout: `BARS` header, entry count at 0xC, the crc32 name hashes sorted, then (record, header
//! copy) offset pairs, a second sorted hash list (a subset; new names stay out of it), the
//! records in hash order, and the header copies from a 0x40-aligned start.

use super::bwav::le32;
use crate::error::{Error as E, Res};
use crate::rsizetable::{crc32, hash};

pub const BARS: &str = "Sound/Resource/BGM_Static.bars.zs";
/// The stream whose record shape and loudness the pack songs take.
pub const REFERENCE: &str = "BGM_House";

fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn align(v: usize, a: usize) -> usize {
    v.div_ceil(a) * a
}

#[derive(Clone)]
enum Twin {
    Old(usize),
    New(Vec<u8>),
}

#[derive(Clone)]
struct Entry {
    hash: u32,
    record: Vec<u8>,
    copy: Twin,
}

pub struct Bank {
    head: Vec<u8>,
    entries: Vec<Entry>,
    extra: Vec<u8>,
    copies: Vec<u8>,
}

fn bad() -> E {
    E::Format("BGM_Static.bars: the music bank is not laid out as expected")
}

fn get(b: &[u8], o: usize) -> Res<u32> {
    b.get(o..o + 4).map(|_| le32(b, o)).ok_or_else(bad)
}

/// The name a record holds.
pub fn name_of(record: &[u8]) -> Option<String> {
    let at: usize = 0x24 + le32(record, 0x24) as usize;
    let s: &[u8] = record.get(at..)?.split(|c| *c == 0).next()?;
    String::from_utf8(s.to_vec()).ok()
}

impl Bank {
    pub fn parse(b: &[u8]) -> Res<Bank> {
        if !b.starts_with(b"BARS") {
            return Err(bad());
        }
        let n: usize = get(b, 0xC)? as usize;
        let ex: usize = 0x10 + 12 * n;
        let m: usize = get(b, ex)? as usize;
        let extra: Vec<u8> = b.get(ex..ex + 4 + 4 * m).ok_or_else(bad)?.to_vec();
        let mut pairs: Vec<(u32, usize, usize)> = Vec::with_capacity(n);
        for i in 0..n {
            pairs.push((get(b, 0x10 + 4 * i)?, get(b, 0x10 + 4 * n + 8 * i)? as usize, get(b, 0x10 + 4 * n + 8 * i + 4)? as usize));
        }
        let start: usize = pairs.iter().map(|p| p.2).min().ok_or_else(bad)?;
        let mut entries: Vec<Entry> = Vec::with_capacity(n);
        for (h, a, w) in pairs {
            let len: usize = get(b, a + 8)? as usize;
            let record: Vec<u8> = b.get(a..a + len).ok_or_else(bad)?.to_vec();
            if w < start || w > b.len() {
                return Err(bad());
            }
            entries.push(Entry { hash: h, record, copy: Twin::Old(w - start) });
        }
        Ok(Bank { head: b[..0x10].to_vec(), entries, extra, copies: b[start..].to_vec() })
    }

    pub fn record(&self, name: &str) -> Option<&[u8]> {
        let h: u32 = hash(name);
        self.entries.iter().find(|e| e.hash == h).map(|e| e.record.as_slice())
    }

    /// The game name whose hash `name` would take, if any.
    pub fn taken_by(&self, name: &str) -> Option<String> {
        self.record(name).and_then(name_of).filter(|n| n != name)
    }

    /// Adds an entry, or replaces the one of the same name.
    pub fn set(&mut self, name: &str, record: Vec<u8>, copy: Vec<u8>) -> Res<()> {
        let h: u32 = hash(name);
        let e: Entry = Entry { hash: h, record, copy: Twin::New(copy) };
        match self.entries.iter_mut().find(|x| x.hash == h) {
            Some(x) if name_of(&x.record).as_deref() == Some(name) => *x = e,
            Some(_) => return Err(E::Msg(format!("custom music: the song name {name} has the same hash as a game track; rename the file"))),
            None => self.entries.push(e),
        }
        Ok(())
    }

    pub fn write(&self) -> Vec<u8> {
        let mut es: Vec<&Entry> = self.entries.iter().collect();
        es.sort_by_key(|e| e.hash);
        let n: usize = es.len();
        let mut b: Vec<u8> = self.head.clone();
        b.resize(0x10 + 12 * n, 0);
        b.extend_from_slice(&self.extra);
        let mut record_at: Vec<usize> = Vec::with_capacity(n);
        for e in &es {
            record_at.push(b.len());
            b.extend_from_slice(&e.record);
        }
        b.resize(align(b.len(), 0x40), 0);
        let start: usize = b.len();
        b.extend_from_slice(&self.copies);
        let mut copy_at: Vec<usize> = Vec::with_capacity(n);
        for e in &es {
            match &e.copy {
                Twin::Old(r) => copy_at.push(start + r),
                Twin::New(c) => {
                    b.resize(align(b.len(), 0x40), 0);
                    copy_at.push(b.len());
                    b.extend_from_slice(c);
                }
            }
        }
        for (i, e) in es.iter().enumerate() {
            put32(&mut b, 0x10 + 4 * i, e.hash);
            put32(&mut b, 0x10 + 4 * n + 8 * i, record_at[i] as u32);
            put32(&mut b, 0x10 + 4 * n + 8 * i + 4, copy_at[i] as u32);
        }
        let len: u32 = b.len() as u32;
        put32(&mut b, 4, len);
        put32(&mut b, 0xC, n as u32);
        b
    }
}

/// A record for `name`, shaped on `template` (one with no markers): the name, its crc32, the
/// loop flag (bit 2) and the peak and RMS floats; the other loudness floats stay the template's.
pub fn record(template: &[u8], name: &str, peak: f32, rms: f32, loops: bool) -> Res<Vec<u8>> {
    if template.len() < 0x50 || le32(template, 0x24) != 0x2C {
        return Err(E::Format("BGM_Static.bars: the reference record has markers"));
    }
    let mut a: Vec<u8> = template[..0x50].to_vec();
    a.extend_from_slice(name.as_bytes());
    a.push(0);
    a.resize(align(a.len(), 4), 0);
    let n: u32 = a.len() as u32;
    put32(&mut a, 8, n);
    put32(&mut a, 0x28, crc32(name.as_bytes()));
    let flag: u32 = (le32(template, 0x2C) & !4) | if loops { 4 } else { 0 };
    put32(&mut a, 0x2C, flag);
    a[0x3C..0x40].copy_from_slice(&peak.to_le_bytes());
    a[0x40..0x44].copy_from_slice(&rms.to_le_bytes());
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = std::path::PathBuf::from(std::env::var("OOTRR_ROMFS").ok()?);
        Romfs::open(&p).ok().filter(|r| r.has(BARS).unwrap_or(false))
    }

    #[test]
    fn the_game_bank_rebuilds_byte_identical_and_takes_new_names() {
        let Some(mut rf) = real() else {
            eprintln!("skipped, no RomFS");
            return;
        };
        let raw: Vec<u8> = rf.read_zs(BARS).unwrap();
        let mut bank: Bank = Bank::parse(&raw).unwrap();
        assert!(bank.write() == raw);
        let template: Vec<u8> = bank.record(REFERENCE).unwrap().to_vec();
        assert_eq!(name_of(&template).as_deref(), Some(REFERENCE));
        let copy: Vec<u8> = vec![7; 0xA8];
        bank.set("BGM_OOTRR_Test", record(&template, "BGM_OOTRR_Test", 0.5, 0.04, true).unwrap(), copy.clone()).unwrap();
        let out: Vec<u8> = bank.write();
        let again: Bank = Bank::parse(&out).unwrap();
        assert_eq!(le32(&out, 0xC), 348);
        assert_eq!(le32(&out, 4) as usize, out.len());
        let n: usize = 348;
        let hashes: Vec<u32> = (0..n).map(|i| le32(&out, 0x10 + 4 * i)).collect();
        assert!(hashes.windows(2).all(|w| w[0] < w[1]));
        let i: usize = hashes.iter().position(|h| *h == hash("BGM_OOTRR_Test")).unwrap();
        let w: usize = le32(&out, 0x10 + 4 * n + 8 * i + 4) as usize;
        assert_eq!(w % 0x40, 0);
        assert!(out[w..w + 0xA8] == copy[..]);
        assert_eq!(name_of(again.record("BGM_OOTRR_Test").unwrap()).as_deref(), Some("BGM_OOTRR_Test"));
        let old: Bank = Bank::parse(&raw).unwrap();
        for e in &old.entries {
            let name: String = name_of(&e.record).unwrap();
            assert!(again.record(&name).unwrap() == e.record.as_slice(), "{name}");
        }
        assert!(bank.set("BGM_OOTRR_Test", record(&template, "BGM_OOTRR_Test", 0.5, 0.04, false).unwrap(), copy).is_ok());
    }
}
