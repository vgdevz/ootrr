//! The music editor on the Cosmetics tab: the places music plays at, the songs of a custom music
//! folder, and whole shuffles to start from.

use std::collections::BTreeSet as BS;
use std::path::PathBuf as PB;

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

/// The songs of the folder in `b` ("folder"), as (pack name, file name); none for no folder.
fn songs(b: &Json) -> Hr<Vec<(String, String, bool)>> {
    let Some(raw) = body::opt_text(b, "folder")?.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Vec::new());
    };
    let d: PB = pathsafe::abs(raw)?;
    if !d.is_dir() {
        return Ok(Vec::new());
    }
    music_pack::song_names(&d).map_err(|e| refuse(&format!("Custom music folder: {e}")))
}

/// Every place, with its group and kind, and the songs of the custom folder.
pub fn places(b: &Json) -> Hr<Json> {
    let list: Vec<Json> = SPOTS
        .iter()
        .map(|s| Json::obj().with("key", s.key.into()).with("label", s.label.into()).with("group", s.group.into()).with("kind", s.kind.into()).with("gives", s.gives.into()))
        .collect();
    let songs: Vec<Json> = songs(b)?.into_iter().map(|(k, f, fanfare)| Json::obj().with("key", k.into()).with("file", f.into()).with("fanfare", fanfare.into())).collect();
    Ok(Json::obj().with("groups", Json::strs(GROUPS.iter().copied())).with("places", list.into()).with("songs", songs.into()))
}

/// A whole shuffle by the Music shuffle in `b` ("music"), songs of "folder" included: every
/// place and its track.
pub fn roll(b: &Json) -> Hr<Json> {
    let m: Music = match body::opt_text(b, "music")? {
        None | Some("") => Music::Grouped,
        Some(s) => Music::parse(s).ok_or_else(|| refuse("Music: use off, grouped, anywhere or none."))?,
    };
    let names: BS<String> = songs(b)?.into_iter().map(|x| x.0).collect();
    let mut out: Json = Json::obj();
    for (place, track) in roll_music(m, &fresh_seed(), &names) {
        out.put(&place, track.into());
    }
    Ok(Json::obj().with("music", out))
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
        let song: bool = t.starts_with(music_pack::PREFIX) && t.len() <= music_pack::NAME_MAX + 4 && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
        let game: bool = music_places::spot(t).is_some();
        if !song && !game {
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
