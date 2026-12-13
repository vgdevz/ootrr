//! The music editor on the Music tab: the places music plays at, the songs of a custom music
//! folder, and whole shuffles to start from.

use std::collections::BTreeSet as BS;
use std::fs;
use std::path::PathBuf as PB;
use std::sync::Mutex;

use ootrr_core::cosmetic::{fresh_seed, roll_music, Music};
use ootrr_core::json::Json;
use ootrr_core::music_pack;
use ootrr_core::music_places::{self, GROUPS, SPOTS};

use crate::body;
use crate::error::{Fail, Hr};
use crate::pathsafe;

fn refuse(m: &str) -> Fail {
    Fail::new(422, m)
}

/// The songs a music editor request names: the folder in `b` ("folder") and the N64 ROM
/// ("rom", else one in the folder). A request for the same folder and ROM, with no file in
/// either changed, is answered from the last reading, so the editor can ask again whenever the
/// window comes back into view.
struct Songs {
    list: Vec<music_pack::Listed>,
    notes: Vec<String>,
}

/// What a folder and ROM held when they were read: each file's name, size and time.
fn stamp(dir: &std::path::Path, rom: Option<&std::path::Path>) -> String {
    let mut parts: Vec<String> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let m: fs::Metadata = e.metadata().ok()?;
                    let t: u64 = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
                    m.is_file().then(|| format!("{}:{}:{t}", e.file_name().to_string_lossy(), m.len()))
                })
                .collect()
        })
        .unwrap_or_default();
    parts.sort();
    if let Some(r) = rom {
        let m: Option<fs::Metadata> = fs::metadata(r).ok();
        parts.push(format!("rom {}:{}", r.display(), m.map_or(0, |m| m.len())));
    }
    format!("{}|{}", dir.display(), parts.join("|"))
}

static LAST: Mutex<Option<(String, std::sync::Arc<Songs>)>> = Mutex::new(None);

fn songs(b: &Json) -> Hr<std::sync::Arc<Songs>> {
    let none = || std::sync::Arc::new(Songs { list: Vec::new(), notes: Vec::new() });
    let Some(raw) = body::opt_text(b, "folder")?.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(none());
    };
    let d: PB = pathsafe::abs(raw)?;
    if !d.is_dir() {
        return Ok(none());
    }
    let rom: Option<PB> = match body::opt_text(b, "rom")?.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => Some(pathsafe::abs(r)?).filter(|p| p.is_file()),
        None => None,
    };
    let key: String = stamp(&d, rom.as_deref());
    if let Some((k, v)) = LAST.lock().ok().and_then(|g| g.clone()) {
        if k == key {
            return Ok(v);
        }
    }
    let (list, notes) = music_pack::song_list(&d, rom.as_deref()).map_err(|e| refuse(&format!("Custom music folder: {e}")))?;
    let got = std::sync::Arc::new(Songs { list, notes });
    if let Ok(mut g) = LAST.lock() {
        *g = Some((key, got.clone()));
    }
    Ok(got)
}

/// Every place, with its group and kind, and the songs of the custom folder: each with why it
/// cannot play, when it cannot.
pub fn places(b: &Json) -> Hr<Json> {
    let list: Vec<Json> = SPOTS
        .iter()
        .map(|s| Json::obj().with("key", s.key.into()).with("label", s.label.into()).with("group", s.group.into()).with("kind", s.kind.into()).with("gives", s.gives.into()))
        .collect();
    let got = songs(b)?;
    let songs: Vec<Json> = got
        .list
        .iter()
        .map(|s| {
            let o: Json = Json::obj().with("key", s.name.as_str().into()).with("file", s.source.as_str().into()).with("fanfare", s.fanfare.into());
            match &s.why {
                Some(w) => o.with("why", w.as_str().into()),
                None => o,
            }
        })
        .collect();
    Ok(Json::obj()
        .with("groups", Json::strs(GROUPS.iter().copied()))
        .with("places", list.into())
        .with("songs", songs.into())
        .with("notes", Json::strs(got.notes.iter().map(String::as_str))))
}

/// A whole shuffle by the Music shuffle in `b` ("music"), songs of "folder" that can play
/// included and "blocked" tracks left out: every place and its track.
pub fn roll(b: &Json) -> Hr<Json> {
    let m: Music = match body::opt_text(b, "music")? {
        None | Some("") => Music::Grouped,
        Some(s) => Music::parse(s).ok_or_else(|| refuse("Music: use off, grouped, anywhere or none."))?,
    };
    let names: BS<String> = songs(b)?.list.iter().filter(|s| s.why.is_none()).map(|s| s.name.clone()).collect();
    let blocked: BS<String> = blocked(b, "blocked")?;
    let mut out: Json = Json::obj();
    for (place, track) in roll_music(m, &fresh_seed(), &names, &blocked) {
        out.put(&place, track.into());
    }
    Ok(Json::obj().with("music", out))
}

/// The most tracks a request may block: every game place and a very large music pack.
const BLOCK_MOST: usize = 20_000;

/// Whether `t` is a track name: a game place's track or a pack song name.
fn is_track(t: &str) -> bool {
    let song: bool = t.starts_with(music_pack::PREFIX) && t.len() <= music_pack::NAME_MAX + 4 && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    song || music_places::spot(t).is_some()
}

/// Checks the blocked tracks of a request (`key`, a list of track names). Names that are no
/// track are refused; songs that left the folder are kept, as they simply match nothing.
pub fn blocked(b: &Json, key: &str) -> Hr<BS<String>> {
    let Some(v) = b.get(key) else {
        return Ok(BS::new());
    };
    let a: &[Json] = v.as_arr().ok_or_else(|| refuse("Blocked music: a list of track names."))?;
    if a.len() > BLOCK_MOST {
        return Err(refuse("Blocked music: too many tracks."));
    }
    let mut out: BS<String> = BS::new();
    for x in a {
        let t: &str = x.as_str().ok_or_else(|| refuse("Blocked music: each is a track name."))?;
        if !is_track(t) {
            return Err(refuse(&format!("Blocked music: {t} is not a track.")));
        }
        out.insert(t.to_string());
    }
    Ok(out)
}

/// Checks the hand picks of a build request ("music_picks", place key to track key): known
/// places, and tracks that may play there (a song of the folder, checked again at build).
pub fn picks(b: &Json) -> Hr<std::collections::BTreeMap<String, String>> {
    let mut out = std::collections::BTreeMap::new();
    let Some(v) = b.get("music_picks") else {
        return Ok(out);
    };
    let o: &[(String, Json)] = v.as_obj().ok_or_else(|| refuse("Music picks: a list of places and tracks."))?;
    if o.len() > SPOTS.len() {
        return Err(refuse("Music picks: too many places."));
    }
    for (place, x) in o {
        let t: &str = x.as_str().ok_or_else(|| refuse("Music picks: each pick is a track name."))?;
        let Some(s) = music_places::spot(place) else {
            return Err(refuse(&format!("Music picks: {place} is not a place music plays at.")));
        };
        if !is_track(t) {
            return Err(refuse(&format!("Music picks: {t} is not a track ({}).", s.label)));
        }
        out.insert(place.clone(), t.to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_rolls_cover_every_place() {
        let p: Json = places(&Json::obj()).unwrap();
        assert_eq!(p.get("places").and_then(|x| x.as_arr()).unwrap().len(), SPOTS.len());
        assert!(p.get("songs").and_then(|x| x.as_arr()).unwrap().is_empty());
        for m in ["grouped", "anywhere", "off"] {
            let r: Json = roll(&Json::obj().with("music", m.into())).unwrap();
            let o: &[(String, Json)] = r.get("music").and_then(|x| x.as_obj()).unwrap();
            assert_eq!(o.len(), SPOTS.len());
            assert!(o.iter().all(|(k, v)| music_places::fits(k, v.as_str().unwrap(), &BS::new())));
        }
        assert!(roll(&Json::obj().with("music", "loud".into())).is_err());
        let r: Json = roll(&Json::obj().with("music", "grouped".into()).with("blocked", Json::strs(["BGM_GoronCity", "BGM_ZoraDomain"]))).unwrap();
        let o: &[(String, Json)] = r.get("music").and_then(|x| x.as_obj()).unwrap();
        assert!(o.iter().all(|(k, v)| k == v.as_str().unwrap() || !["BGM_GoronCity", "BGM_ZoraDomain"].contains(&v.as_str().unwrap())));
    }

    #[test]
    fn blocked_tracks_are_checked() {
        let with = |v: Json| blocked(&Json::obj().with("b", v), "b");
        assert_eq!(with(Json::strs(["BGM_GoronCity", "BGM_OOTRR_Song"])).unwrap().len(), 2);
        assert!(with(Json::strs(["../evil"])).is_err());
        assert!(with("BGM_GoronCity".into()).is_err());
        assert!(blocked(&Json::obj(), "b").unwrap().is_empty());
    }

    #[test]
    fn songs_say_why_they_cannot_play_and_a_new_file_is_seen_at_once() {
        let d: PB = std::env::temp_dir().join(format!("ootrr_api_music_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("One.wav"), b"not read here").unwrap();
        let ask = || places(&Json::obj().with("folder", pathsafe::text(&d).as_str().into())).unwrap();
        let first: Json = ask();
        let songs = |j: &Json| j.get("songs").and_then(|x| x.as_arr()).unwrap().len();
        assert_eq!(songs(&first), 1);
        assert!(first.get("songs").and_then(|x| x.as_arr()).unwrap()[0].get("why").is_none(), "a WAV song can play");
        fs::write(d.join("Two.wav"), b"not read here").unwrap();
        assert_eq!(songs(&ask()), 2, "a song added to the folder shows on the next ask");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn picks_are_checked() {
        let pick = |p: &str, t: &str| picks(&Json::obj().with("music_picks", Json::obj().with(p, t.into())));
        assert_eq!(pick("BGM_GoronCity", "BGM_OOTRR_My_Song").unwrap().get("BGM_GoronCity").map(String::as_str), Some("BGM_OOTRR_My_Song"));
        assert!(pick("BGM_GoronCity", "BGM_SEQ_FIELDRA0").is_ok());
        assert!(pick("Nowhere", "BGM_GoronCity").is_err());
        assert!(pick("BGM_GoronCity", "../evil").is_err());
        assert!(picks(&Json::obj()).unwrap().is_empty());
    }
}
