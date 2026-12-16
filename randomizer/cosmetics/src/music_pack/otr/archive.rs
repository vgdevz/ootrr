use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::Path as P;

use crate::error::{Error as E, Res};
use super::super::ogg;
use super::inflate;

const ZLIB: u8 = 0x02;
const COMPRESSED: u32 = 0x200;
const IMPLODED: u32 = 0x100;
const ENCRYPTED: u32 = 0x1_0000;
const SINGLE: u32 = 0x100_0000;
const FILE_MAX: usize = 4 << 20;
/// The largest audio file of a streamed-audio pack read.
const AUDIO_MAX: usize = 256 << 20;
/// The largest resource description (XML) of a pack read.
const XML_MAX: usize = 1 << 20;
const RESOURCE_HEAD: usize = 64;
const SEQUENCE_KIND: &[u8] = b"QESO";
const FOLDER: &str = "custom/music/";
const BAD: E = E::Format("custom music: the pack is damaged or is not an .otr file");

fn crypt_table() -> Vec<u32> {
    let mut t: Vec<u32> = vec![0; 0x500];
    let mut seed: u32 = 0x0010_0001;
    for i in 0..0x100 {
        for k in 0..5 {
            seed = (seed * 125 + 3) % 0x2A_AAAB;
            let high: u32 = (seed & 0xFFFF) << 16;
            seed = (seed * 125 + 3) % 0x2A_AAAB;
            t[i + k * 0x100] = high | (seed & 0xFFFF);
        }
    }
    t
}

fn hash(t: &[u32], name: &[u8], kind: usize) -> u32 {
    let mut a: u32 = 0x7FED_7FED;
    let mut b: u32 = 0xEEEE_EEEE;
    for c in name {
        let c: u32 = u32::from(c.to_ascii_uppercase());
        a = t[(kind << 8) + c as usize] ^ a.wrapping_add(b);
        b = c.wrapping_add(a).wrapping_add(b).wrapping_add(b << 5).wrapping_add(3);
    }
    a
}

fn decrypt(t: &[u32], data: &[u8], mut key: u32) -> Vec<u32> {
    let mut seed: u32 = 0xEEEE_EEEE;
    data.chunks_exact(4)
        .map(|w| {
            seed = seed.wrapping_add(t[0x400 + (key & 0xFF) as usize]);
            let v: u32 = u32::from_le_bytes([w[0], w[1], w[2], w[3]]) ^ key.wrapping_add(seed);
            key = (!key << 21).wrapping_add(0x1111_1111) | (key >> 11);
            seed = v.wrapping_add(seed).wrapping_add(seed << 5).wrapping_add(3);
            v
        })
        .collect()
}

fn le(b: &[u8], at: usize) -> Res<u32> {
    let w: &[u8] = b.get(at..at + 4).ok_or(BAD)?;
    Ok(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

struct Archive {
    data: Vec<u8>,
    sector: usize,
    table: Vec<u32>,
    hashes: Vec<u32>,
    blocks: Vec<u32>,
}

impl Archive {
    fn open(data: Vec<u8>) -> Res<Archive> {
        if data.get(..4) != Some(b"MPQ\x1a") {
            return Err(BAD);
        }
        let shift: u32 = le(&data, 12)? >> 16;
        if shift > 12 {
            return Err(BAD);
        }
        let table: Vec<u32> = crypt_table();
        let part = |at: usize, count: usize, key: &str| -> Res<Vec<u32>> {
            let from: usize = le(&data, at)? as usize;
            let bytes: &[u8] = data.get(from..from.saturating_add(count.saturating_mul(16))).ok_or(BAD)?;
            Ok(decrypt(&table, bytes, hash(&table, key.as_bytes(), 3)))
        };
        let hashes: Vec<u32> = part(16, le(&data, 24)? as usize, "(HASH TABLE)")?;
        let blocks: Vec<u32> = part(20, le(&data, 28)? as usize, "(BLOCK TABLE)")?;
        Ok(Archive { sector: 512 << shift, table, hashes, blocks, data })
    }

    fn read(&self, name: &[u8]) -> Res<Option<Vec<u8>>> {
        match self.locate(name)? {
            Some(loc) if loc.size <= FILE_MAX => take_from(&self.data, &loc).map(Some),
            Some(_) => Err(E::Format("custom music: the pack holds a file too large to read")),
            None => Ok(None),
        }
    }

    /// Where a file is, by name.
    fn locate(&self, name: &[u8]) -> Res<Option<Loc>> {
        let n: usize = self.hashes.len() / 4;
        if n == 0 {
            return Err(BAD);
        }
        let (a, b): (u32, u32) = (hash(&self.table, name, 1), hash(&self.table, name, 2));
        let start: usize = hash(&self.table, name, 0) as usize % n;
        for k in 0..n {
            let row: &[u32] = &self.hashes[(start + k) % n * 4..][..4];
            if row[3] == 0xFFFF_FFFF {
                break;
            }
            if row[0] == a && row[1] == b {
                return self.loc(row[3] as usize).map(Some);
            }
        }
        Ok(None)
    }

    fn loc(&self, index: usize) -> Res<Loc> {
        let row: &[u32] = self.blocks.get(index * 4..index * 4 + 4).ok_or(BAD)?;
        let (from, packed, size, flags): (usize, usize, usize, u32) = (row[0] as usize, row[1] as usize, row[2] as usize, row[3]);
        if flags & (ENCRYPTED | IMPLODED) != 0 {
            return Err(E::Format("custom music: the pack stores a file in a way that is not supported"));
        }
        let how: How = if flags & COMPRESSED == 0 { How::Stored } else { How::Mpq { single: flags & SINGLE != 0, sector: self.sector } };
        Ok(Loc { from, packed, size, how })
    }
}

/// Where a file is in a pack, to read it again when its song is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loc {
    from: usize,
    packed: usize,
    size: usize,
    how: How,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Stored,
    Deflate,
    Mpq { single: bool, sector: usize },
}

/// A file of a pack, from the pack's bytes (`data` starts where the pack does).
fn take_from(data: &[u8], loc: &Loc) -> Res<Vec<u8>> {
    let raw: &[u8] = data.get(loc.from..loc.from.saturating_add(loc.packed)).ok_or(BAD)?;
    match loc.how {
        How::Stored => Ok(raw.get(..loc.size).ok_or(BAD)?.to_vec()),
        How::Deflate => inflate::raw(raw, loc.size),
        How::Mpq { single: true, .. } => unpack(raw, loc.size),
        How::Mpq { single: false, sector } => {
            let count: usize = loc.size.div_ceil(sector);
            let mut out: Vec<u8> = Vec::with_capacity(loc.size);
            for k in 0..count {
                let (a, b): (usize, usize) = (le(raw, 4 * k)? as usize, le(raw, 4 * k + 4)? as usize);
                out.extend(unpack(raw.get(a..b).ok_or(BAD)?, sector.min(loc.size - out.len()))?);
            }
            Ok(out)
        }
    }
}

/// Reads one file of the pack `file` again, by where the scan found it.
pub fn take(file: &P, loc: &Loc) -> Res<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f: fs::File = fs::File::open(file).map_err(|e| E::Msg(format!("custom music: {} could not be read: {e}", file.display())))?;
    f.seek(SeekFrom::Start(loc.from as u64))?;
    let mut raw: Vec<u8> = vec![0; loc.packed];
    f.read_exact(&mut raw).map_err(|_| E::Format("custom music: the pack changed since it was read; build again"))?;
    take_from(&raw, &Loc { from: 0, ..loc.clone() })
}

fn unpack(chunk: &[u8], size: usize) -> Res<Vec<u8>> {
    if chunk.len() == size {
        return Ok(chunk.to_vec());
    }
    if chunk.first() != Some(&ZLIB) {
        return Err(E::Format("custom music: the pack uses a compression that is not supported"));
    }
    inflate::zlib(&chunk[1..], size)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tune {
    pub name: String,
    pub fanfare: bool,
    pub data: Vec<u8>,
    pub fonts: Vec<u8>,
}

pub fn is_fanfare(path: &str) -> bool {
    path.rsplit('_').next().is_some_and(|t| t.eq_ignore_ascii_case("fanfare"))
}

pub fn label(path: &str) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    file.rsplit_once('_').map_or(file, |x| x.0).to_string()
}

pub fn sequence(path: &str, raw: &[u8]) -> Option<Tune> {
    if raw.get(4..8) != Some(SEQUENCE_KIND) {
        return None;
    }
    let size: usize = u32::from_le_bytes(raw.get(RESOURCE_HEAD..RESOURCE_HEAD + 4)?.try_into().ok()?) as usize;
    let from: usize = RESOURCE_HEAD + 4;
    let data: &[u8] = raw.get(from..from.checked_add(size)?)?;
    let rest: &[u8] = raw.get(from + size..)?;
    let count: usize = u32::from_le_bytes(rest.get(3..7)?.try_into().ok()?) as usize;
    if count == 0 || count > 16 {
        return None;
    }
    let fonts: Vec<u8> = rest.get(7..7 + count)?.to_vec();
    Some(Tune { name: label(path), fanfare: is_fanfare(path), data: data.to_vec(), fonts })
}

/// A song of a streamed-audio pack: an Ogg Vorbis or WAV file, played as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub name: String,
    pub fanfare: bool,
    /// Where its audio is in the pack: one file, or one per channel (left, right).
    pub locs: Vec<Loc>,
    /// The loop (first and last sample) the pack gives it, if any.
    pub lp: Option<(u64, u64)>,
    /// The rate its samples play at, when the pack says (its instrument's tuning): it can differ
    /// from the rate the audio decodes at.
    pub rate: Option<u32>,
}

/// What a pack holds: N64 sequences, and streamed audio.
#[derive(Default)]
pub struct Contents {
    pub tunes: Vec<Tune>,
    pub clips: Vec<Clip>,
}

/// Whether bytes are a WAV file.
pub fn is_wav(b: &[u8]) -> bool {
    b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WAVE"
}

/// The song name of an audio file of a pack (its file name without the extension or closing
/// `_bgm` / `_fanfare` / `_META` / `_Sample` words), and whether one of those words is `fanfare`.
fn clip_name(path: &str) -> (String, bool) {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    let mut file: &str = match file.rsplit_once('.') {
        Some((stem, ext)) if ["ogg", "oga", "wav"].iter().any(|x| ext.eq_ignore_ascii_case(x)) => stem,
        _ => file,
    };
    let mut fanfare: bool = false;
    while let Some((stem, word)) = file.rsplit_once('_') {
        if stem.is_empty() || !["bgm", "fanfare", "meta", "sample"].iter().any(|x| word.eq_ignore_ascii_case(x)) {
            break;
        }
        fanfare |= word.eq_ignore_ascii_case("fanfare");
        file = stem;
    }
    (file.to_string(), fanfare)
}

/// The value of an attribute of an XML tag's text.
fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let pat: String = format!("{key}=\"");
    let mut from: usize = 0;
    while let Some(i) = tag[from..].find(&pat) {
        let at: usize = from + i;
        if tag[..at].ends_with(|c: char| c.is_whitespace()) {
            let v: &str = &tag[at + pat.len()..];
            return v.split('"').next();
        }
        from = at + pat.len();
    }
    None
}

/// The resource description (sample XML) naming the audio file `path`: its loop, and whether
/// the description is a fanfare's.
fn described(xml: &[(String, String)], path: &str) -> (Option<(u64, u64)>, bool) {
    let bare: &str = path.trim_start_matches('/');
    for (name, text) in xml {
        if !attrs(text, "Path").iter().any(|v| unescape(v).trim_start_matches('/') == bare) {
            continue;
        }
        let head: &str = text.trim_start().split('>').next().unwrap_or("");
        let fanfare: bool = is_fanfare(name) || attr(head, "Fanfare").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        return (sample_loop(text), fanfare);
    }
    (None, false)
}

/// The song name of a streamed sequence description: its file name without `_SEQ.xml`, a
/// closing `_bgm` / `_fanfare` word, or the audio extension the pack tool left in it.
fn seq_name(path: &str) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    let mut file: &str = file;
    loop {
        let before: &str = file;
        for end in ["_fanfare", "_bgm", "_SEQ.xml", ".mp3", ".ogg", ".wav", ".flac", ".opus"] {
            let at: usize = file.len().saturating_sub(end.len());
            if at > 0 && file.as_bytes()[at..].eq_ignore_ascii_case(end.as_bytes()) {
                file = &file[..at];
            }
        }
        if file == before {
            return file.trim().to_string();
        }
    }
}

/// The part of a description file's name that names its song: the file name before `_SEQ`,
/// `_FONT` or `_SAMPLE`.
fn stem_of(path: &str) -> &str {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    ["_SEQ.xml", "_FONT.xml", "_SAMPLE.xml"].iter().find_map(|k| file.find(k).map(|i| &file[..i])).unwrap_or(file)
}

/// An attribute value with its XML escapes (`&apos;` and the like) undone.
fn unescape(v: &str) -> String {
    if !v.contains('&') {
        return v.to_string();
    }
    let mut out: String = String::new();
    let mut rest: &str = v;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name: &str = &rest[1..end];
        let c: Option<char> = match name {
            "apos" => Some('\''),
            "quot" => Some('"'),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            _ => name.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Every value of an attribute in a description's text, in order.
fn attrs<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let pat: String = format!(" {key}=\"");
    text.match_indices(&pat).filter_map(|(i, _)| text[i + pat.len()..].split('"').next()).collect()
}

/// The loop of a sample description: from its `ADPCMLoop`, when it repeats.
fn sample_loop(text: &str) -> Option<(u64, u64)> {
    let i: usize = text.find("<ADPCMLoop")?;
    let tag: &str = text[i..].split('>').next()?;
    let (s, e): (u64, u64) = (attr(tag, "Start")?.trim().parse().ok()?, attr(tag, "End")?.trim().parse().ok()?);
    let count: i64 = attr(tag, "Count").and_then(|c| c.trim().parse().ok()).unwrap_or(-1);
    if count == 0 {
        return None;
    }
    e.checked_sub(1).filter(|x| *x > s).map(|x| (s, x))
}

/// The songs of a streamed-audio pack, as Ship of Harkinian plays them: each streamed sequence
/// (`custom/music/<song>_SEQ.xml`, `_fanfare` for a fanfare) uses the sound font of its song,
/// whose instruments name a sample per channel (left, then right); each sample names its audio
/// file and loop, and the instrument's tuning (times 32000) is the rate the samples play at.
/// Returns the songs and the audio files they use.
fn streamed(xml: &BM<String, String>, files: &BM<String, Loc>) -> (Vec<Clip>, BS<String>) {
    let mut out: Vec<Clip> = Vec::new();
    let mut used: BS<String> = BS::new();
    for (path, text) in xml.range(FOLDER.to_string()..).take_while(|(k, _)| k.starts_with(FOLDER)) {
        let Some(head) = text.trim_start().strip_prefix("<Sequence") else {
            continue;
        };
        let head: &str = head.split('>').next().unwrap_or("");
        if !attr(head, "Streamed").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
            continue;
        }
        let stem: &str = stem_of(path);
        let Some(font) = xml.iter().find(|(k, v)| v.trim_start().starts_with("<SoundFont") && stem_of(k) == stem).map(|x| x.1) else {
            continue;
        };
        let rate: Option<u32> = attrs(font, "Tuning").first().and_then(|t| t.trim().parse::<f64>().ok()).filter(|t| *t > 0.0).map(|t| (t * 32000.0).round() as u32);
        let mut locs: Vec<Loc> = Vec::new();
        let mut lp: Option<(u64, u64)> = None;
        let mut whole: bool = true;
        for r in attrs(font, "SampleRef") {
            let Some(sample) = xml.get(unescape(r).trim_start_matches('/')) else {
                whole = false;
                continue;
            };
            let Some(audio) = attr(sample, "Path").map(|p| unescape(p).trim_start_matches('/').to_string()) else {
                whole = false;
                continue;
            };
            let audio: &str = &audio;
            let Some(loc) = files.get(audio) else {
                whole = false;
                continue;
            };
            if locs.is_empty() {
                lp = sample_loop(sample);
            }
            used.insert(audio.to_string());
            locs.push(loc.clone());
        }
        if locs.is_empty() || !whole {
            continue;
        }
        locs.truncate(2);
        let looped: bool = !attr(head, "Looped").is_some_and(|v| v.eq_ignore_ascii_case("false"));
        out.push(Clip { name: seq_name(path), fanfare: is_fanfare(path) || !looped, locs, lp, rate });
    }
    (out, used)
}

/// What a pack holds, from its files (path and where each is). Sequences in `custom/music` are
/// tunes; streamed sequences are songs made from their audio files (see `streamed`); other Ogg
/// and WAV files anywhere are songs of their own, with the loop a sample description gives.
fn contents(data: &[u8], files: Vec<(String, Loc)>) -> Res<Contents> {
    let mut out: Contents = Contents::default();
    let mut audio: Vec<(String, Loc)> = Vec::new();
    let mut xml: Vec<(String, String)> = Vec::new();
    let all: BM<String, Loc> = files.iter().cloned().collect();
    for (name, loc) in files {
        if loc.size > AUDIO_MAX {
            continue;
        }
        let in_folder: bool = name.starts_with(FOLDER);
        let raw: Vec<u8> = match take_from(data, &loc) {
            Ok(r) => r,
            Err(e) if in_folder => return Err(e),
            Err(_) => continue,
        };
        if let Some(t) = in_folder.then(|| sequence(&name, &raw)).flatten() {
            out.tunes.push(t);
            continue;
        }
        if ogg::is_ogg(&raw) || is_wav(&raw) {
            audio.push((name, loc));
        } else if raw.len() <= XML_MAX && raw.trim_ascii_start().starts_with(b"<") {
            xml.push((name, String::from_utf8_lossy(&raw).into_owned()));
        }
    }
    let by_name: BM<String, String> = xml.iter().cloned().collect();
    let (songs, used): (Vec<Clip>, BS<String>) = streamed(&by_name, &all);
    out.clips.extend(songs);
    for (path, loc) in audio.into_iter().filter(|(p, _)| !used.contains(p)) {
        let (lp, described_fanfare): (Option<(u64, u64)>, bool) = described(&xml, &path);
        let (name, fanfare): (String, bool) = clip_name(&path);
        out.clips.push(Clip { name, fanfare: fanfare || described_fanfare, locs: vec![loc], lp, rate: None });
    }
    Ok(out)
}

/// The files of an .o2r pack: a zip archive holding the same resources as an .otr.
fn zip_files(data: &[u8]) -> Res<Vec<(String, Loc)>> {
    let le16 = |at: usize| -> Res<usize> { Ok(u16::from_le_bytes(data.get(at..at + 2).ok_or(BAD)?.try_into().map_err(|_| BAD)?) as usize) };
    let end: usize = (0..data.len().saturating_sub(21)).rev().take(0x1_0000 + 22).find(|&i| data[i..].starts_with(b"PK\x05\x06")).ok_or(BAD)?;
    let count: usize = le16(end + 10)?;
    let mut at: usize = le(data, end + 16)? as usize;
    let mut out: Vec<(String, Loc)> = Vec::new();
    for _ in 0..count {
        if !data.get(at..).is_some_and(|d| d.starts_with(b"PK\x01\x02")) {
            return Err(BAD);
        }
        let (method, packed, size): (usize, usize, usize) = (le16(at + 10)?, le(data, at + 20)? as usize, le(data, at + 24)? as usize);
        let (nlen, xlen, clen): (usize, usize, usize) = (le16(at + 28)?, le16(at + 30)?, le16(at + 32)?);
        let local: usize = le(data, at + 42)? as usize;
        let name: String = String::from_utf8_lossy(data.get(at + 46..at + 46 + nlen).ok_or(BAD)?).replace('\\', "/");
        at += 46 + nlen + xlen + clen;
        if name.ends_with('/') {
            continue;
        }
        let from: usize = local + 30 + le16(local + 26)? + le16(local + 28)?;
        let how: How = match method {
            0 => How::Stored,
            8 => How::Deflate,
            _ => continue,
        };
        out.push((name, Loc { from, packed, size, how }));
    }
    Ok(out)
}

/// The tunes of an .o2r pack.
#[cfg(test)]
fn read_zip(data: &[u8]) -> Res<Vec<Tune>> {
    Ok(contents(data, zip_files(data)?)?.tunes)
}

/// What an .otr (MPQ) or .o2r (zip) pack holds: its sequences, and its streamed songs (Ogg
/// Vorbis or WAV files).
pub fn read(file: &P) -> Res<Contents> {
    let data: Vec<u8> = fs::read(file).map_err(|e| E::Msg(format!("custom music: {} could not be read: {e}", file.display())))?;
    let mut out: Contents = if data.starts_with(b"PK\x03\x04") {
        let files: Vec<(String, Loc)> = zip_files(&data)?;
        contents(&data, files)?
    } else {
        let archive: Archive = Archive::open(data)?;
        let list: Vec<u8> = archive.read(b"(listfile)")?.ok_or(E::Format("custom music: the pack has no file list"))?;
        let mut files: Vec<(String, Loc)> = Vec::new();
        for line in list.split(|c| *c == b'\r' || *c == b'\n').filter(|l| !l.is_empty()) {
            let name: String = String::from_utf8_lossy(line).replace('\\', "/");
            match archive.locate(line) {
                Ok(Some(loc)) => files.push((name, loc)),
                Ok(None) => {}
                Err(e) if name.starts_with(FOLDER) => return Err(e),
                Err(_) => {}
            }
        }
        contents(&archive.data, files)?
    };
    out.tunes.sort_by(|a, b| a.name.cmp(&b.name));
    out.clips.sort_by(|a, b| a.name.cmp(&b.name));
    if out.tunes.is_empty() && out.clips.is_empty() {
        return Err(E::Format("custom music: the pack holds no Ship of Harkinian music"));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_last_underscore_word_says_whether_a_tune_is_a_fanfare() {
        assert!(is_fanfare("custom/music/Game - Win_Fanfare"));
        assert!(!is_fanfare("custom/music/Game - Fanfare Field_bgm"));
        assert_eq!(label("custom/music/A_B - Town_bgm"), "A_B - Town");
    }

    fn resource() -> Vec<u8> {
        let mut raw: Vec<u8> = vec![0; RESOURCE_HEAD];
        raw[4..8].copy_from_slice(SEQUENCE_KIND);
        raw.extend(3u32.to_le_bytes());
        raw.extend([0xD3, 0x20, 0xFF]);
        raw.extend([0, 2, 1]);
        raw.extend(1u32.to_le_bytes());
        raw.push(3);
        raw
    }

    /// A zip with stored entries, as an .o2r pack is laid out.
    pub(crate) fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut dir: Vec<u8> = Vec::new();
        for (name, body) in entries {
            let at: u32 = out.len() as u32;
            out.extend(b"PK\x03\x04");
            out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(*body);
            dir.extend(b"PK\x01\x02");
            dir.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            dir.extend((body.len() as u32).to_le_bytes());
            dir.extend((body.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]);
            dir.extend(at.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let start: u32 = out.len() as u32;
        out.extend(&dir);
        out.extend(b"PK\x05\x06");
        out.extend([0; 4]);
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0; 2]);
        out
    }

    #[test]
    fn an_o2r_zip_gives_its_tunes_and_skips_other_files() {
        let r: Vec<u8> = resource();
        let z: Vec<u8> = zip(&[("custom/music/Town_bgm", &r), ("textures/x", b"no"), ("custom/music/Win_fanfare", &r)]);
        let tunes: Vec<Tune> = read_zip(&z).unwrap();
        let got: Vec<(&str, bool)> = tunes.iter().map(|t| (t.name.as_str(), t.fanfare)).collect();
        assert_eq!(got, [("Town", false), ("Win", true)]);
        let f: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_o2r_{}.o2r", std::process::id()));
        fs::write(&f, &z).unwrap();
        assert_eq!(read(&f).unwrap().tunes.len(), 2);
        fs::write(&f, zip(&[("textures/x", b"no")])).unwrap();
        assert!(read(&f).is_err(), "a pack with no music is refused");
        let _ = fs::remove_file(&f);
    }

    #[test]
    fn a_streamed_pack_gives_its_audio_files_with_the_loop_and_fanfare_its_descriptions_give() {
        let ogg: &[u8] = b"OggS-not-decoded-here";
        let wav: &[u8] = b"RIFF\0\0\0\0WAVEfmt ";
        let sample: &str = "<Sample Codec=\"S16\" CustomFormat=\"ogg\" Path=\"custom/sound/Town_bgm.ogg\">\n  <ADPCMLoop Start=\"1000\" End=\"5000\" Count=\"-1\"/>\n</Sample>";
        let off: &str = "<Sample CustomFormat=\"wav\" Path=\"custom/sound/Hall_META\"><ADPCMLoop Start=\"0\" End=\"0\" Count=\"0\"/></Sample>";
        let z: Vec<u8> = zip(&[
            ("custom/sound/Town_bgm.ogg", ogg),
            ("custom/samples/Town_Sample", sample.as_bytes()),
            ("custom/sound/Hall_META", wav),
            ("custom/samples/Hall_Sample", off.as_bytes()),
            ("custom/sound/Win_fanfare.ogg", ogg),
            ("custom/music/Town_bgm", b"<Sequence Streamed=\"true\"/>"),
            ("textures/x", b"no"),
        ]);
        let c: Contents = contents(&z, zip_files(&z).unwrap()).unwrap();
        assert!(c.tunes.is_empty());
        let got: Vec<(&str, bool, Option<(u64, u64)>)> = c.clips.iter().map(|x| (x.name.as_str(), x.fanfare, x.lp)).collect();
        assert_eq!(got, [("Town", false, Some((1000, 4999))), ("Hall", false, None), ("Win", true, None)]);
        assert_eq!(take_from(&z, &c.clips[0].locs[0]).unwrap(), ogg);
        let f: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_streamed_{}.o2r", std::process::id()));
        fs::write(&f, &z).unwrap();
        let again: Contents = read(&f).unwrap();
        assert_eq!(take(&f, &again.clips[1].locs[0]).unwrap(), ogg, "sorted by name, read again from the file");
        let _ = fs::remove_file(&f);
    }

    #[test]
    fn audio_file_names_lose_their_extension_and_closing_words() {
        assert_eq!(clip_name("a/Game - Town_bgm.ogg"), ("Game - Town".to_string(), false));
        assert_eq!(clip_name("a/Win_fanfare_META"), ("Win".to_string(), true));
        assert_eq!(clip_name("My_Song.OGG"), ("My_Song".to_string(), false));
        assert_eq!(clip_name("_bgm"), ("_bgm".to_string(), false));
        assert_eq!(attr("<S XPath=\"no\" Path=\"yes\"", "Path"), Some("yes"));
    }

    #[test]
    fn a_description_name_outside_ascii_loses_its_closing_words_like_any_other() {
        assert_eq!(seq_name("custom/music/Pokémon_SEQ.xml"), "Pokémon");
        assert_eq!(seq_name("custom/music/Pokémon_bgm_SEQ.xml"), "Pokémon");
        assert_eq!(seq_name("custom/music/Pokémon_Fanfare.ogg_SEQ.xml"), "Pokémon");
        assert_eq!(seq_name("custom/music/Музыка_SEQ.xml"), "Музыка");
        assert_eq!(seq_name("custom/music/Музыка_bgm_SEQ.xml"), "Музыка");
        assert_eq!(seq_name("custom/music/Музыка_fanfare_SEQ.xml"), "Музыка");
        assert_eq!(seq_name("é_SEQ.xml"), "é");
        assert_eq!(seq_name("éé"), "éé");
        assert_eq!(seq_name("ЖЖЖЖ"), "ЖЖЖЖ");
        assert_eq!(seq_name("custom/music/Town_bgm_SEQ.xml"), "Town");
        assert_eq!(seq_name("custom/music/Game - Win_FANFARE.OGG_seq.XML"), "Game - Win");
        assert_eq!(seq_name("custom/music/Town"), "Town");
        assert_eq!(seq_name("_bgm"), "_bgm");
        assert_eq!(seq_name("x_bgm"), "x");
    }

    #[test]
    fn a_sequence_resource_gives_its_notes_and_instrument_sets_and_a_short_one_is_left_out() {
        let mut raw: Vec<u8> = vec![0; RESOURCE_HEAD];
        raw[4..8].copy_from_slice(SEQUENCE_KIND);
        raw.extend(3u32.to_le_bytes());
        raw.extend([0xD3, 0x20, 0xFF]);
        raw.extend([0, 2, 1]);
        raw.extend(1u32.to_le_bytes());
        raw.push(3);
        let t: Tune = sequence("custom/music/x_bgm", &raw).unwrap();
        assert_eq!((t.data, t.fonts, t.fanfare), (vec![0xD3, 0x20, 0xFF], vec![3], false));
        assert_eq!(sequence("custom/music/x_bgm", &raw[..raw.len() - 1]), None);
    }
}
