//! Custom music from a folder of WAV and Ogg Vorbis songs, and Ship of Harkinian music packs.
//!
//! The songs are encoded once into a cache (the app's data folder, or a folder inside the song
//! folder from the command line), named `BGM_OOTRR_*.bwav`. A seed adds the song names (a record
//! and header copy each in `BGM_Static.bars`, the names at the end of the SLink string table, the
//! music events pointed at them) and carries only the songs it plays, in
//! `Sound/Resource/Stream`. Those are hard links to the cache where the file system allows it,
//! so a seed's songs take no more disk space however many seeds use them; else they are copied.
//! Streams have no size table row, so the songs never clash with another mod.

pub mod bank;
pub mod bwav;
mod dsp;
pub mod ogg;
pub mod otr;

use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::slink::Link;
use bank::Bank;

/// The cache folder inside the song folder, when no other cache is given.
pub const CACHE: &str = "OOTRR music cache";
/// The music pack of earlier builds, inside the song folder: removed, the cache replaces it.
const OLD_PACK: &str = "OOTRR Music Pack";
pub const PREFIX: &str = "BGM_OOTRR_";
/// The prefix of a fanfare song: one that plays once, and only at fanfare places. A WAV file or
/// pack tune is a fanfare when the last `_` word of its name is `fanfare` (as in SoH packs).
pub const FANFARE: &str = "BGM_OOTRR_FF_";
const STREAM: &str = "Sound/Resource/Stream";
const LIST: &str = "songs.txt";
pub const NAME_MAX: usize = 48;
const LONGEST: f64 = 600.0;
const SHORTEST: f64 = 0.25;
const MOST_THREADS: usize = 8;
/// The most the song cache keeps (bytes): past it, the songs used longest ago leave it. A seed
/// keeps its own songs (its links hold them); a song that left is encoded again when dealt.
const CACHE_MOST: u64 = 2 << 30;
/// Fanfares are mixed louder than music, as the game's own are: their loudness (RMS) is about
/// twice the music's.
const FANFARE_GAIN: f32 = 2.0;
/// The loudest sample a song may reach (-1..1). The game's music peaks near 0.2 and its fanfares
/// near 0.3, so a song with a quiet stretch is not lifted into a much louder peak than theirs.
const MUSIC_PEAK: f64 = 0.5;
const FANFARE_PEAK: f64 = 0.4;
/// The longest a fanfare plays (seconds): a longer one is cut, fading out over `FANFARE_FADE`.
/// The game's longest fanfares (a Spiritual Stone, a Medallion) last 12 to 15 seconds and its
/// item fanfares 2 to 4; the music waits for a fanfare to end, so a long one holds it up.
pub const FANFARE_MOST: f64 = 8.0;
const FANFARE_FADE: f64 = 1.5;

/// Whether a song name is a fanfare song.
pub fn is_fanfare(name: &str) -> bool {
    name.starts_with(FANFARE)
}

/// Where a song comes from.
pub enum From {
    Wav(PB),
    Ogg(PB),
    Tune(otr::Tune),
    /// A streamed song of a pack (the pack file), an Ogg Vorbis or WAV file inside it.
    Clip(PB, otr::archive::Clip),
}

pub struct Song {
    pub name: String,
    /// The file it was made from, by file name; for a pack tune, the pack and the tune.
    pub source: String,
    /// The song's own title: the tune's name, or the file name without its extension.
    pub title: String,
    pub fanfare: bool,
    from: From,
    stamp: String,
    /// Whether the cache holds it, made from this very file.
    made: bool,
}

pub struct Pack {
    pub dir: PB,
    pub songs: Vec<Song>,
    band: Option<otr::Band>,
}

impl Pack {
    /// The songs the cache holds, so dealing them costs no encoding.
    pub fn made(&self) -> BS<String> {
        self.songs.iter().filter(|s| s.made).map(|s| s.name.clone()).collect()
    }

    pub fn stream(&self, name: &str) -> PB {
        self.dir.join(format!("{name}.bwav"))
    }

    /// How long the song `name` plays, in seconds, once the cache holds it.
    pub fn seconds(&self, name: &str) -> Option<f64> {
        use std::io::Read;
        let mut head: Vec<u8> = vec![0; 0x50];
        let mut f: fs::File = fs::File::open(self.stream(name)).ok()?;
        f.read_exact(&mut head).ok()?;
        bwav::seconds(&head)
    }

    /// The fanfare songs.
    pub fn fanfares(&self) -> BS<String> {
        self.songs.iter().filter(|s| s.fanfare).map(|s| s.name.clone()).collect()
    }

    pub fn names(&self) -> BS<String> {
        self.songs.iter().map(|s| s.name.clone()).collect()
    }

    pub fn source<'a>(&'a self, name: &'a str) -> &'a str {
        self.songs.iter().find(|s| s.name == name).map_or(name, |s| s.source.as_str())
    }

    /// The title of the song `name`, or the name itself when the pack has no such song.
    pub fn title<'a>(&'a self, name: &'a str) -> &'a str {
        self.songs.iter().find(|s| s.name == name).map_or(name, |s| s.title.as_str())
    }
}

/// The cache folder for the songs of `music` under the cache root `root`: one per song folder.
pub fn cache_dir(root: &P, music: &P) -> PB {
    let key: String = music.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    root.join(format!("{:08x}", crate::rsizetable::crc32(key.as_bytes())))
}

/// The stream name for a song file: `BGM_OOTRR_` and its file name in letters, digits and `_`.
pub fn name_for(stem: &str) -> String {
    named(PREFIX, stem)
}

fn named(prefix: &str, stem: &str) -> String {
    let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let mut squashed: String = String::new();
    for c in clean.chars() {
        if !(c == '_' && squashed.ends_with('_')) {
            squashed.push(c);
        }
    }
    let mut body: String = squashed.trim_matches('_').to_string();
    if body.is_empty() {
        body = "Song".to_string();
    }
    body.truncate(NAME_MAX - prefix.len());
    format!("{prefix}{}", body.trim_end_matches('_'))
}

/// The version of the encoding rules, part of each song's stamp: a song the cache holds from
/// older rules is encoded again. 2: loops end at their loop's end, peaks capped, fanfares cut.
/// 3: tunes that loop with a counted loop of 0 loop there; tunes with no loop fade out.
/// 4: tunes are searched for their loop for 6 minutes, not 150 s (MIDI-made tunes wait out the
/// whole song before they jump back), and a loop back to the start plays once.
const RULES: u32 = 4;

fn stamp(m: &fs::Metadata) -> String {
    let t: u64 = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    format!("{}:{t}:r{RULES}", m.len())
}

/// One song found in a folder: its source label, where it comes from, the stamp of its file,
/// whether it is a fanfare, and the name it is named from.
struct Found {
    source: String,
    from: From,
    stamp: String,
    fanfare: bool,
    stem: String,
}

/// The songs of a folder, sorted by file: each WAV file, and each tune of each music pack.
/// A pack that cannot be read is left out with a note.
fn found(music: &P) -> Res<(Vec<Found>, Vec<String>)> {
    let mut files: Vec<(String, PB, fs::Metadata)> = Vec::new();
    for e in fs::read_dir(music)? {
        let e: fs::DirEntry = e?;
        let m: fs::Metadata = e.metadata()?;
        if m.is_file() {
            files.push((e.file_name().to_string_lossy().to_string(), e.path(), m));
        }
    }
    files.sort_by_key(|x| x.0.to_ascii_lowercase());
    let mut out: Vec<Found> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for (file, path, m) in files {
        let st: String = stamp(&m);
        let lower: String = file.to_ascii_lowercase();
        if lower.ends_with(".wav") || lower.ends_with(".ogg") {
            let stem: String = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Song").to_string();
            let fanfare: bool = otr::archive::is_fanfare(&stem);
            let stem: String = if fanfare { otr::archive::label(&stem) } else { stem };
            let from: From = if lower.ends_with(".ogg") { From::Ogg(path) } else { From::Wav(path) };
            out.push(Found { source: file, from, stamp: st, fanfare, stem });
        } else if otr::is_pack(&file) {
            match otr::archive::read(&path) {
                Ok(c) => {
                    for t in c.tunes {
                        out.push(Found { source: format!("{file}: {}", t.name), stem: t.name.clone(), fanfare: t.fanfare, stamp: st.clone(), from: From::Tune(t) });
                    }
                    for k in c.clips {
                        out.push(Found { source: format!("{file}: {}", k.name), stem: k.name.clone(), fanfare: k.fanfare, stamp: st.clone(), from: From::Clip(path.clone(), k) });
                    }
                }
                Err(e) => notes.push(format!("Custom music: the pack {file} was left out: {e}.")),
            }
        }
    }
    Ok((out, notes))
}

fn read_list(pack: &P) -> BM<String, (String, String)> {
    let text: String = fs::read_to_string(pack.join(LIST)).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, '\t');
            let (name, stamp, source) = (it.next()?, it.next()?, it.next()?);
            Some((source.to_string(), (name.to_string(), stamp.to_string())))
        })
        .collect()
}

/// Cuts a fanfare longer than `FANFARE_MOST` seconds, fading it out at the end.
fn cut_fanfare(chs: &mut [Vec<f32>], rate: u32) {
    let most: usize = (FANFARE_MOST * rate as f64) as usize;
    if chs.first().is_none_or(|c| c.len() <= most) {
        return;
    }
    let fade: usize = (FANFARE_FADE * rate as f64) as usize;
    for c in chs.iter_mut() {
        c.truncate(most);
        for (i, x) in c.iter_mut().rev().take(fade).enumerate() {
            *x *= i as f32 / fade as f32;
        }
    }
}

/// Encodes one song from its channels at `rate` (-1..1), at the loudness `target` (RMS).
/// `lp` is the loop (first and last sample) at `rate`; a song with none loops whole, and a
/// fanfare never loops and is cut to `FANFARE_MOST` seconds. A looping song ends at its loop's
/// end, as every looping track of the game does: the stream loops at the end of its audio.
fn encode(chs: Vec<Vec<f32>>, rate: u32, lp: Option<(u32, u32)>, fanfare: bool, target: f32) -> Res<Vec<u8>> {
    let seconds: f64 = chs.first().map_or(0, |c| c.len()) as f64 / rate as f64;
    if seconds < SHORTEST {
        return Err(E::Format("it is too short"));
    }
    if seconds > LONGEST {
        return Err(E::Msg(format!("it is {:.0} minutes long; the most is {:.0}", seconds / 60.0, LONGEST / 60.0)));
    }
    let mut chs: Vec<Vec<f32>> = chs;
    if fanfare {
        cut_fanfare(&mut chs, rate);
    }
    if chs.len() == 1 {
        chs.push(chs[0].clone());
    }
    chs.truncate(2);
    let mut chs: Vec<Vec<f32>> = chs.iter().map(|c| bwav::resample(c, rate, bwav::RATE)).collect();
    let ns: u32 = chs[0].len() as u32;
    let lp: Option<(u32, u32)> = match lp {
        _ if fanfare => None,
        Some((s, e)) if e > s => {
            let k: f64 = bwav::RATE as f64 / rate as f64;
            let end: u32 = (((e + 1) as f64 * k).round() as u32).min(ns);
            let start: u32 = ((s as f64 * k).round() as u32).min(end.saturating_sub(14));
            Some((start, end))
        }
        _ => Some((0, ns)),
    };
    if let Some((_, end)) = lp {
        chs.iter_mut().for_each(|c| c.truncate(end as usize));
    }
    let ns: u32 = chs[0].len() as u32;
    let sum: f64 = chs.iter().flat_map(|c| c.iter()).map(|x| (*x as f64).powi(2)).sum();
    let rms: f64 = (sum / (2.0 * ns.max(1) as f64)).sqrt();
    let peak: f64 = chs.iter().flat_map(|c| c.iter()).fold(0f32, |m, x| m.max(x.abs())) as f64;
    if peak < 1e-4 {
        return Err(E::Format("it is silent"));
    }
    let target: f64 = if fanfare { (target * FANFARE_GAIN) as f64 } else { target as f64 };
    let gain: f64 = (target / rms.max(1e-9)).min(if fanfare { FANFARE_PEAK } else { MUSIC_PEAK } / peak);
    let pcm: Vec<Vec<i16>> = chs.iter().map(|c| c.iter().map(|x| ((*x as f64 * gain).clamp(-1.0, 1.0) * 32767.0).round() as i16).collect()).collect();
    Ok(bwav::build(&pcm, lp))
}

/// Makes the stream of one song.
fn make_one(song: &Song, band: Option<&otr::Band>, target: f32) -> Res<Vec<u8>> {
    match &song.from {
        From::Wav(path) => {
            let w: bwav::Wav = bwav::read_wav(&fs::read(path)?)?;
            encode(w.ch, w.rate, w.lp.map(|(s, e)| (s as u32, e as u32)), song.fanfare, target)
        }
        From::Ogg(path) => {
            let w: bwav::Wav = ogg::read(&fs::read(path)?)?;
            encode(w.ch, w.rate, w.lp.map(|(s, e)| (s as u32, e as u32)), song.fanfare, target)
        }
        From::Clip(pack, clip) => {
            let mut parts: Vec<bwav::Wav> = Vec::new();
            for loc in &clip.locs {
                let raw: Vec<u8> = otr::archive::take(pack, loc)?;
                parts.push(if ogg::is_ogg(&raw) {
                    ogg::read(&raw)?
                } else if otr::archive::is_wav(&raw) {
                    bwav::read_wav(&raw)?
                } else {
                    return Err(E::Format("its audio is in a format that cannot be read (only Ogg Vorbis, Ogg Opus and WAV)"));
                });
            }
            let first: &bwav::Wav = parts.first().ok_or(E::Format("it has no audio"))?;
            let (decoded, tags): (u32, Option<(u64, u64)>) = (first.rate, first.lp);
            let mut ch: Vec<Vec<f32>> = if parts.len() == 1 { parts.remove(0).ch } else { parts.into_iter().filter_map(|w| w.ch.into_iter().next()).collect() };
            let len: usize = ch.iter().map(Vec::len).min().unwrap_or(0);
            ch.iter_mut().for_each(|c| c.truncate(len));
            let lp: Option<(u64, u64)> = clip.lp.or(tags);
            encode(ch, clip.rate.unwrap_or(decoded), lp.map(|(s, e)| (s as u32, e as u32)), song.fanfare, target)
        }
        From::Tune(t) => {
            let band: &otr::Band = band.ok_or(E::Format("music pack songs need the N64 ROM"))?;
            let (ch, repeat): (Vec<Vec<f32>>, Option<usize>) = band.play(t)?;
            let len: usize = ch[0].len();
            encode(ch, otr::RATE as u32, repeat.map(|r| (r as u32, len.saturating_sub(1) as u32)), song.fanfare, target)
        }
    }
}

/// The pack name of each song, in order: its name from its stem, with `_2`, `_3`... after it
/// when another song, or the game (`clash`), has it.
fn name_all(found: &[Found], clash: &mut dyn FnMut(&str) -> bool) -> Vec<String> {
    let mut taken: BS<String> = BS::new();
    let mut out: Vec<String> = Vec::new();
    for f in found {
        let base: String = named(if f.fanfare { FANFARE } else { PREFIX }, &f.stem);
        let mut name: String = base.clone();
        let mut i: usize = 2;
        while taken.contains(&name.to_ascii_lowercase()) || clash(&name) {
            name = format!("{base}_{i}");
            i += 1;
        }
        taken.insert(name.to_ascii_lowercase());
        out.push(name);
    }
    out
}

/// The songs of a music folder as the seed will name them, with their sources and whether each
/// is a fanfare, without reading the game or encoding anything (for the music editor). A song
/// whose name hash meets a game track is renamed at build, so a pick of it may then be left to
/// the shuffle.
pub fn song_names(music: &P) -> Res<Vec<(String, String, bool)>> {
    if !music.is_dir() {
        return Err(E::Msg(format!("custom music: the folder {} does not exist", music.display())));
    }
    let (found, _): (Vec<Found>, Vec<String>) = found(music)?;
    let names: Vec<String> = name_all(&found, &mut |_| false);
    Ok(names.into_iter().zip(found).map(|(n, f)| (n, f.source, f.fanfare)).collect())
}

/// A song of a music folder as the music editor shows it.
pub struct Listed {
    /// The name the seed gives it.
    pub name: String,
    /// The file it comes from; for a pack tune, the pack and the tune.
    pub source: String,
    pub fanfare: bool,
    /// Why the song cannot play, as a build would find it; none when it can.
    pub why: Option<String>,
}

/// The songs of a music folder, named as the seed will name them, with what keeps any of them
/// from playing: a pack tune needs the N64 ROM (`rom`, or one in the folder) and every
/// instrument set it uses. Nothing is encoded. Notes say which packs could not be read.
pub fn song_list(music: &P, rom: Option<&P>) -> Res<(Vec<Listed>, Vec<String>)> {
    if !music.is_dir() {
        return Err(E::Msg(format!("custom music: the folder {} does not exist", music.display())));
    }
    let (found, notes): (Vec<Found>, Vec<String>) = found(music)?;
    let names: Vec<String> = name_all(&found, &mut |_| false);
    let in_folder: Option<PB> = rom_in(music);
    let rom: Option<&P> = rom.or(in_folder.as_deref());
    let mut band: Result<otr::Band, String> = if !found.iter().any(|f| matches!(f.from, From::Tune(_))) {
        Err(String::new())
    } else {
        match rom {
            None => Err("pack songs need your Ocarina of Time N64 ROM".to_string()),
            Some(r) => otr::Band::open(r).map_err(|e| format!("the N64 ROM cannot be used: {e}")),
        }
    };
    let out: Vec<Listed> = names
        .into_iter()
        .zip(found)
        .map(|(name, f)| {
            let why: Option<String> = match (&f.from, &mut band) {
                (From::Wav(_) | From::Ogg(_) | From::Clip(..), _) => None,
                (From::Tune(t), Ok(b)) => (!b.load(t)).then(|| "it uses instruments your N64 ROM lacks".to_string()),
                (From::Tune(_), Err(e)) => Some(e.clone()),
            };
            Listed { name, source: f.source, fanfare: f.fanfare, why }
        })
        .collect();
    Ok((out, notes))
}

/// An N64 ROM file in the song folder (.z64, .n64 or .v64), for music packs when none is given.
pub fn rom_in(music: &P) -> Option<PB> {
    let mut roms: Vec<PB> = fs::read_dir(music).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["z64", "n64", "v64"].iter().any(|k| x.eq_ignore_ascii_case(k)))).collect();
    roms.sort();
    roms.into_iter().next()
}

/// Whether a file name is a song a folder can hold: a WAV or Ogg file, or a music pack.
pub fn is_song_file(name: &str) -> bool {
    let n: String = name.to_ascii_lowercase();
    n.ends_with(".wav") || n.ends_with(".ogg") || otr::is_pack(name)
}

/// Finds the songs in `music` (WAV and Ogg Vorbis files, and the songs of .otr/.o2r music
/// packs: their sequences need the N64 ROM `rom`, or one in the folder; their streamed audio
/// does not) and names them; nothing is encoded yet (see
/// `make`). Notes say what was left out.
pub fn scan(music: &P, cache: &P, rom: Option<&P>, rf: &mut Romfs) -> Res<(Pack, Vec<String>)> {
    let in_folder: Option<PB> = rom_in(music);
    let rom: Option<&P> = rom.or(in_folder.as_deref());
    if !music.is_dir() {
        return Err(E::Msg(format!("custom music: the folder {} does not exist", music.display())));
    }
    let old: PB = music.join(OLD_PACK);
    if old.join(LIST).is_file() {
        let _ = fs::remove_dir_all(&old);
    }
    fs::create_dir_all(cache)?;
    let game: Bank = Bank::parse(&rf.read_zs(bank::BARS)?)?;
    let (mut found, mut notes): (Vec<Found>, Vec<String>) = found(music)?;
    let tunes: usize = found.iter().filter(|f| matches!(f.from, From::Tune(_))).count();
    let mut band: Option<otr::Band> = None;
    if tunes > 0 {
        match rom.map(otr::Band::open) {
            Some(Ok(mut b)) => {
                let before: usize = found.len();
                found.retain(|f| match &f.from {
                    From::Tune(t) => b.load(t),
                    _ => true,
                });
                if found.len() < before {
                    notes.push(format!("Custom music: {} pack songs were left out, as they use instruments the N64 ROM lacks.", before - found.len()));
                }
                band = Some(b);
            }
            Some(Err(e)) => {
                found.retain(|f| !matches!(f.from, From::Tune(_)));
                notes.push(format!("Custom music: the {tunes} music pack songs were left out: {e}."));
            }
            None => {
                found.retain(|f| !matches!(f.from, From::Tune(_)));
                notes.push(format!("Custom music: the {tunes} music pack songs were left out, as they need your Ocarina of Time N64 ROM (set the N64 ROM for music packs)."));
            }
        }
    }
    if found.is_empty() {
        return Err(E::Msg(format!("custom music: {} has no song that can be used. {}", music.display(), notes.join(" "))));
    }
    let known: BM<String, (String, String)> = read_list(cache);
    let names: Vec<String> = name_all(&found, &mut |name| {
        if let Some(g) = game.taken_by(name) {
            notes.push(format!("Custom music: {name} would share a name hash with the game track {g}; the song was given another name."));
        }
        game.record(name).is_some()
    });
    let songs: Vec<Song> = found
        .into_iter()
        .zip(names)
        .map(|(f, name)| {
            let made: bool = known.get(&f.source).is_some_and(|(n, s)| *n == name && *s == f.stamp) && cache.join(format!("{name}.bwav")).is_file();
            Song { name, source: f.source, title: f.stem, fanfare: f.fanfare, from: f.from, stamp: f.stamp, made }
        })
        .collect();
    Ok((Pack { dir: cache.to_path_buf(), songs, band }, notes))
}

/// Removes the songs used longest ago from the cache folder `dir` while it holds more than
/// `most` bytes, never one in `keep`. Returns the names removed.
fn trim_cache(dir: &P, keep: &BS<String>, most: u64) -> Res<BS<String>> {
    let mut files: Vec<(std::time::SystemTime, u64, String, PB)> = Vec::new();
    for e in fs::read_dir(dir)? {
        let e: fs::DirEntry = e?;
        let p: PB = e.path();
        let m: fs::Metadata = e.metadata()?;
        let stem: String = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        if p.extension().is_some_and(|x| x == "bwav") && stem.starts_with(PREFIX) {
            files.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), stem, p));
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    let mut gone: BS<String> = BS::new();
    for (_, len, name, p) in files {
        if total <= most {
            break;
        }
        if keep.contains(&name) {
            continue;
        }
        fs::remove_file(&p)?;
        total -= len;
        gone.insert(name);
    }
    Ok(gone)
}

/// Encodes the songs in `used` the cache does not hold yet, and tidies the cache: songs no
/// longer in the folder leave it. Returns the songs that could not be made, with notes.
pub fn make(pack: &mut Pack, used: &BS<String>, rf: &mut Romfs) -> Res<(BS<String>, Vec<String>)> {
    let target: f32 = bwav::level(&bwav::decode(&rf.read(&format!("{STREAM}/{}.bwav", bank::REFERENCE))?)).1;
    let jobs: Vec<usize> = (0..pack.songs.len()).filter(|i| !pack.songs[*i].made && used.contains(&pack.songs[*i].name)).collect();
    let threads: usize = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, MOST_THREADS).min(jobs.len().max(1));
    let (songs, band): (&Vec<Song>, Option<&otr::Band>) = (&pack.songs, pack.band.as_ref());
    // Each thread takes the next song when it is free, so long songs side by side in the
    // folder (a pack of streamed albums) spread over every thread.
    let next: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (jobs, next): (&Vec<usize>, &std::sync::atomic::AtomicUsize) = (&jobs, &next);
    let done: Vec<(usize, Res<Vec<u8>>)> = std::thread::scope(|s| {
        let running: Vec<std::thread::ScopedJoinHandle<Vec<(usize, Res<Vec<u8>>)>>> = (0..threads)
            .map(|_| {
                s.spawn(move || {
                    let mut out: Vec<(usize, Res<Vec<u8>>)> = Vec::new();
                    while let Some(&i) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        out.push((i, make_one(&songs[i], band, target)));
                    }
                    out
                })
            })
            .collect();
        running.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
    });
    let mut failed: BS<String> = BS::new();
    let mut notes: Vec<String> = Vec::new();
    let mut encoded: usize = 0;
    for (i, r) in done {
        let song: &mut Song = &mut pack.songs[i];
        match r {
            Ok(b) => {
                // A seed may hold a hard link to the old file: a new file leaves it unchanged.
                let at: PB = pack.dir.join(format!("{}.bwav", song.name));
                let _ = fs::remove_file(&at);
                fs::write(&at, &b)?;
                song.made = true;
                encoded += 1;
            }
            Err(e) => {
                notes.push(format!("Custom music: {} was skipped: {e}.", song.source));
                failed.insert(song.name.clone());
            }
        }
    }
    for s in pack.songs.iter().filter(|s| s.made && used.contains(&s.name)) {
        if let Ok(f) = fs::File::options().write(true).open(pack.stream(&s.name)) {
            let _ = f.set_modified(std::time::SystemTime::now());
        }
    }
    let gone: BS<String> = trim_cache(&pack.dir, used, CACHE_MOST)?;
    for s in pack.songs.iter_mut().filter(|s| gone.contains(&s.name)) {
        s.made = false;
    }
    let names: BS<String> = pack.names();
    for e in fs::read_dir(&pack.dir)? {
        let p: PB = e?.path();
        let stem: Option<String> = p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string());
        if p.extension().is_some_and(|x| x == "bwav") && stem.as_ref().is_some_and(|s| s.starts_with(PREFIX) && !names.contains(s)) {
            fs::remove_file(&p)?;
        }
    }
    let list: String = pack.songs.iter().filter(|s| s.made).map(|s| format!("{}\t{}\t{}\n", s.name, s.stamp, s.source)).collect();
    fs::write(pack.dir.join(LIST), list)?;
    if encoded > 0 {
        notes.push(format!("Custom music: encoded {encoded} new or changed songs."));
    }
    Ok((failed, notes))
}

/// Adds the songs in `used` to the music bank, starting from the mod's bank or the game's.
/// Returns the old and new unpacked sizes.
pub fn write_bank(mod_root: &P, rf: &mut Romfs, pack: &Pack, used: &BS<String>) -> Res<(usize, usize)> {
    let z: Vec<u8> = rf.read(bank::BARS)?;
    let game: Vec<u8> = rf.zs.decompress(&z)?;
    let at: PB = mod_root.join("romfs").join(bank::BARS);
    let cur: Vec<u8> = if at.is_file() { rf.zs.decompress(&fs::read(&at)?)? } else { game.clone() };
    let mut b: Bank = Bank::parse(&cur)?;
    let template: Vec<u8> = Bank::parse(&game)?.record(bank::REFERENCE).ok_or(E::Format("BGM_Static.bars: the reference track has no record"))?.to_vec();
    for name in used {
        let f: Vec<u8> = fs::read(pack.stream(name))?;
        if !bwav::valid(&f) {
            return Err(E::Msg(format!("custom music: {} in the song cache is damaged; delete it from the cache and build again", pack.source(name))));
        }
        let (peak, rms): (f32, f32) = bwav::level(&bwav::decode(&f));
        b.set(name, bank::record(&template, name, peak, rms, bwav::loops(&f))?, bwav::twin(&f))?;
    }
    let new: Vec<u8> = b.write();
    if let Some(d) = at.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&at, crate::zs::compress_raw(&new, crate::zs::dict_of(&z))?)?;
    Ok((game.len(), new.len()))
}

/// Appends `names` to the end of the SLink string table (the table runs to the end of the
/// file) and makes them known to `link`, so a retarget can point calls at them.
pub fn add_names(raw: &mut Vec<u8>, link: &mut Link, names: &BS<String>) -> Res<()> {
    for n in names {
        if link.names.contains_key(n) {
            continue;
        }
        let at: usize = raw.len() - link.nt;
        if at >= 1 << 24 {
            return Err(E::Format("slink2: the string table is full"));
        }
        raw.extend_from_slice(n.as_bytes());
        raw.push(0);
        link.names.insert(n.clone(), at as u32);
    }
    raw.resize(raw.len().div_ceil(8) * 8, 0);
    let len: u32 = u32::try_from(raw.len()).map_err(|_| E::Format("slink2: the file is too large"))?;
    raw.get_mut(4..8).ok_or(E::Format("slink2: the file is too short"))?.copy_from_slice(&len.to_le_bytes());
    Ok(())
}

/// Puts the songs in `used` into the seed at `mod_root`, as hard links to the cache where the
/// file system allows, else as copies. Returns how many were linked, how many copied, and the
/// bytes copied.
pub fn bundle(pack: &Pack, used: &BS<String>, mod_root: &P) -> Res<(usize, usize, u64)> {
    let dst: PB = mod_root.join("romfs").join(STREAM);
    fs::create_dir_all(&dst)?;
    let (mut linked, mut copied, mut bytes): (usize, usize, u64) = (0, 0, 0);
    for name in used {
        let from: PB = pack.stream(name);
        let at: PB = dst.join(format!("{name}.bwav"));
        let _ = fs::remove_file(&at);
        if fs::hard_link(&from, &at).is_ok() {
            linked += 1;
        } else {
            bytes += fs::copy(&from, &at)?;
            copied += 1;
        }
    }
    Ok((linked, copied, bytes))
}

/// The report line for `bundle`.
pub fn bundle_note(linked: usize, copied: usize, bytes: u64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if linked > 0 {
        parts.push(format!("{linked} linked to the song cache, so they take no extra disk space"));
    }
    if copied > 0 {
        parts.push(format!("{copied} copied ({:.1} MB), as the seed is on another drive than the cache", bytes as f64 / 1_048_576.0));
    }
    format!("Custom music: the seed carries the {} songs it plays: {}.", linked + copied, parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f64, rate: u32, loud: f32) -> Vec<Vec<f32>> {
        let n: usize = (secs * rate as f64) as usize;
        let c: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * loud).collect();
        vec![c.clone(), c]
    }

    #[test]
    fn a_long_fanfare_is_cut_and_fades_out_and_a_loop_ends_the_song() {
        let f: Vec<u8> = encode(tone(48.0, 44100, 0.5), 44100, None, true, 0.0228).unwrap();
        let secs: f64 = bwav::seconds(&f).unwrap();
        assert!((secs - FANFARE_MOST).abs() < 0.01, "{secs}");
        assert!(!bwav::loops(&f));
        let pcm: Vec<Vec<i16>> = bwav::decode(&f);
        assert!(pcm[0].iter().rev().take(200).all(|x| x.abs() < 400), "the end has faded out");
        let lp: Vec<u8> = encode(tone(10.0, 48000, 0.5), 48000, Some((48000, 5 * 48000 - 1)), false, 0.0228).unwrap();
        assert_eq!(bwav::le32(&lp, 0x10 + 8), 5 * 48000, "the audio past the loop is gone");
        assert_eq!(bwav::le32(&lp, 0x10 + 0x3C), 5 * 48000, "the loop ends where the audio ends, as in the game");
        assert_eq!(bwav::le32(&lp, 0x10 + 0x40), 48000);
    }

    #[test]
    fn a_sparse_song_is_not_lifted_past_the_peak_cap() {
        let mut ch: Vec<Vec<f32>> = tone(6.0, 48000, 0.0);
        for c in ch.iter_mut() {
            for (i, x) in c.iter_mut().enumerate().take(4800) {
                *x = (i as f32 * 0.05).sin() * 0.9;
            }
        }
        let f: Vec<u8> = encode(ch.clone(), 48000, None, true, 0.0228).unwrap();
        assert!(bwav::level(&bwav::decode(&f)).0 <= FANFARE_PEAK as f32 + 0.02);
        let m: Vec<u8> = encode(ch, 48000, None, false, 0.0228).unwrap();
        assert!(bwav::level(&bwav::decode(&m)).0 <= MUSIC_PEAK as f32 + 0.02);
    }

    #[test]
    fn fanfare_songs_are_named_apart_and_never_loop() {
        let f = |stem: &str, fanfare: bool| Found { source: stem.to_string(), from: From::Wav(PB::new()), stamp: String::new(), fanfare, stem: stem.to_string() };
        let names: Vec<String> = name_all(&[f("Win", true), f("Win", false), f("Win", true)], &mut |_| false);
        assert_eq!(names, ["BGM_OOTRR_FF_Win", "BGM_OOTRR_Win", "BGM_OOTRR_FF_Win_2"]);
        assert!(is_fanfare(&names[0]) && !is_fanfare(&names[1]));
        let tone: Vec<f32> = (0..48000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        assert!(!bwav::loops(&encode(vec![tone.clone()], 48000, None, true, 0.1).unwrap()));
        assert!(bwav::loops(&encode(vec![tone.clone()], 48000, None, false, 0.1).unwrap()));
        assert!(encode(vec![tone[..100].to_vec()], 48000, None, false, 0.1).is_err(), "too short");
        assert!(otr::is_pack("Darunia's Joy.OTR") && otr::is_pack("x.o2r") && !otr::is_pack("x.wav"));
        assert!(is_song_file("Town.OGG") && is_song_file("x.o2r") && !is_song_file("x.mp3"));
        assert!(is_song_file("a.WAV") && is_song_file("b.otr") && !is_song_file("c.z64"));
    }

    #[test]
    fn ogg_files_and_streamed_pack_songs_are_found_and_encoded() {
        let sine: &[u8] = include_bytes!("testdata/sine-stereo.ogg");
        let dir: PB = std::env::temp_dir().join(format!("ootrr_ogg_songs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Lake.ogg"), sine).unwrap();
        fs::write(dir.join("Win_fanfare.OGG"), sine).unwrap();
        fs::write(dir.join("Streamed.o2r"), otr::archive::tests::zip(&[("custom/sound/Town_bgm.ogg", sine), ("custom/samples/Town", b"<Sample CustomFormat=\"ogg\" Path=\"custom/sound/Town_bgm.ogg\"><ADPCMLoop Start=\"4410\" End=\"8820\" Count=\"-1\"/></Sample>")])).unwrap();
        let (found, notes): (Vec<Found>, Vec<String>) = found(&dir).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let got: Vec<(&str, &str, bool)> = found.iter().map(|f| (f.source.as_str(), f.stem.as_str(), f.fanfare)).collect();
        assert_eq!(got, [("Lake.ogg", "Lake", false), ("Streamed.o2r: Town", "Town", false), ("Win_fanfare.OGG", "Win", true)]);
        let listed: Vec<Listed> = song_list(&dir, None).unwrap().0;
        assert!(listed.iter().all(|l| l.why.is_none()), "no N64 ROM is needed");
        for f in found {
            let song: Song = Song { name: "BGM_OOTRR_x".to_string(), source: f.source, title: f.stem, fanfare: f.fanfare, from: f.from, stamp: String::new(), made: false };
            let b: Vec<u8> = make_one(&song, None, 0.1).unwrap();
            assert!(b.len() > 1000, "{}", song.source);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_streamed_pack_song_joins_its_left_and_right_files_at_the_rate_its_font_gives() {
        let (l, r): (Vec<u8>, Vec<u8>) = (ogg::tests::opus_tone(440.0, 2.0, &[]), ogg::tests::opus_tone(660.0, 2.0, &[]));
        let sample = |side: &str, lp: &str| format!("<Sample Version=\"0\" Codec=\"S16\" CustomFormat=\"ogg\" Size=\"192000\" Path=\"custom/sampleData/Game - Tifa&apos;s Theme.mp3_{side}\">\n    <ADPCMLoop {lp}/>\n</Sample>");
        let font: String = ["L", "R"].map(|s| format!("<Instrument IsValid=\"true\"><NormalNotesSound SampleRef=\"custom/samples/Game - Tifa&apos;s Theme.mp3_{s}_SAMPLE.xml\" Tuning=\"1.378125\"/></Instrument>")).concat();
        let font: String = format!("<SoundFont Version=\"0\"><Drums/><Instruments>{font}</Instruments></SoundFont>");
        let seq: &[u8] = b"<Sequence Index=\"0\" Streamed=\"true\" Length=\"3\" Looped=\"true\" Stereo=\"true\"><FontIndicies><FontIndex FontIdx=\"1\"/></FontIndicies></Sequence>";
        let (sl, sr): (String, String) = (sample("L", "Start=\"4800\" End=\"48000\" Count=\"-1\""), sample("R", "Start=\"4800\" End=\"48000\" Count=\"-1\""));
        let pack: Vec<u8> = otr::archive::tests::zip(&[
            ("custom/samples/Game - Tifa's Theme.mp3_L_SAMPLE.xml", sl.as_bytes()),
            ("custom/sampleData/Game - Tifa's Theme.mp3_L", &l),
            ("custom/samples/Game - Tifa's Theme.mp3_R_SAMPLE.xml", sr.as_bytes()),
            ("custom/sampleData/Game - Tifa's Theme.mp3_R", &r),
            ("custom/fonts/Game - Tifa's Theme.mp3_FONT.xml", font.as_bytes()),
            ("custom/music/Game - Tifa's Theme.mp3_SEQ.xml", seq),
        ]);
        let dir: PB = std::env::temp_dir().join(format!("ootrr_streamed_songs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Game.o2r"), &pack).unwrap();
        let (mut found, notes): (Vec<Found>, Vec<String>) = found(&dir).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(found.len(), 1, "one song, not one per channel");
        let f: Found = found.remove(0);
        assert_eq!((f.source.as_str(), f.stem.as_str(), f.fanfare), ("Game.o2r: Game - Tifa's Theme", "Game - Tifa's Theme", false));
        let From::Clip(_, clip) = &f.from else { panic!("a streamed song") };
        assert_eq!((clip.locs.len(), clip.lp, clip.rate), (2, Some((4800, 47_999)), Some(44_100)));
        let song: Song = Song { name: "BGM_OOTRR_x".to_string(), source: f.source, title: f.stem, fanfare: f.fanfare, from: f.from, stamp: String::new(), made: false };
        assert!(make_one(&song, None, 0.1).unwrap().len() > 10_000);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_drops_the_songs_used_longest_ago_but_never_this_seeds() {
        let d: PB = std::env::temp_dir().join(format!("ootrr_cache_trim_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let t0: std::time::SystemTime = std::time::SystemTime::now();
        for (i, n) in ["BGM_OOTRR_A", "BGM_OOTRR_B", "BGM_OOTRR_C", "BGM_OOTRR_D"].iter().enumerate() {
            let p: PB = d.join(format!("{n}.bwav"));
            fs::write(&p, [0u8; 100]).unwrap();
            fs::File::options().write(true).open(&p).unwrap().set_modified(t0 - std::time::Duration::from_secs(100 - i as u64 * 10)).unwrap();
        }
        fs::write(d.join(LIST), "keep me").unwrap();
        let keep: BS<String> = ["BGM_OOTRR_A".to_string()].into_iter().collect();
        let gone: BS<String> = trim_cache(&d, &keep, 250).unwrap();
        assert_eq!(gone, ["BGM_OOTRR_B".to_string(), "BGM_OOTRR_C".to_string()].into_iter().collect(), "oldest first, A is this seed's");
        assert!(d.join("BGM_OOTRR_A.bwav").is_file() && d.join("BGM_OOTRR_D.bwav").is_file() && d.join(LIST).is_file());
        assert!(trim_cache(&d, &BS::new(), 1000).unwrap().is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn song_names_are_short_plain_and_prefixed() {
        assert_eq!(name_for("Gerudo Valley (Remix) v2"), "BGM_OOTRR_Gerudo_Valley_Remix_v2");
        assert_eq!(name_for("___"), "BGM_OOTRR_Song");
        assert_eq!(name_for("Ünïcode Sóng"), "BGM_OOTRR_n_code_S_ng");
        assert!(name_for(&"x".repeat(200)).len() <= NAME_MAX);
    }

    #[test]
    fn new_names_go_at_the_end_of_the_string_table_and_the_size_is_kept_right() {
        let mut raw: Vec<u8> = vec![0; 0x40];
        raw[..4].copy_from_slice(b"XLNK");
        raw.extend_from_slice(b"BGM_A\0BGM_B\0\0\0");
        let nt: usize = 0x40;
        let mut link: Link = Link { nt, names: [("BGM_A".to_string(), 0u32), ("BGM_B".to_string(), 6)].into_iter().collect(), calls: Vec::new() };
        let names: BS<String> = ["BGM_OOTRR_One".to_string(), "BGM_A".to_string()].into_iter().collect();
        add_names(&mut raw, &mut link, &names).unwrap();
        let at: usize = link.names["BGM_OOTRR_One"] as usize;
        assert_eq!(&raw[nt + at..nt + at + 14], b"BGM_OOTRR_One\0");
        assert_eq!(link.names["BGM_A"], 0);
        assert_eq!(raw.len() % 8, 0);
        assert_eq!(bwav::le32(&raw, 4) as usize, raw.len());
    }
}
