use std::cell::RefCell;
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::collapse;
use crate::colors::{self, Colors};
use crate::error::{Error as E, Res};
use crate::fanfare::{Sort, Sorts};
use crate::music_pack;
use crate::music_places;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sfx::{self, Sfx};
use crate::silence;
use crate::slink::{Link, SLINK};
use crate::zs;

pub const BGM_FILE: &str = "Sound/Bgm/bgm.Product.111.byml.zs";
const STREAM: &str = "Sound/Resource/Stream";
const MARGIN: u32 = 0x400;
const UNSHUFFLED: [&str; 2] = ["BGM_DungeonBoss_Ganon", "BGM_EscapeFromGanonTower"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Music {
    Off,
    Grouped,
    Anywhere,
    Silent,
}

impl Music {
    pub fn parse(s: &str) -> Option<Music> {
        match s {
            "off" => Some(Music::Off),
            "grouped" => Some(Music::Grouped),
            "anywhere" => Some(Music::Anywhere),
            "none" => Some(Music::Silent),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Music::Off => "off",
            Music::Grouped => "grouped",
            Music::Anywhere => "anywhere",
            Music::Silent => "none",
        }
    }

    pub fn shuffles(self) -> bool {
        matches!(self, Music::Grouped | Music::Anywhere)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cosmetics {
    pub music: Music,
    pub sfx: Sfx,
    pub colors: Colors,
    pub seed: String,
    pub title: bool,
    /// The OOTRR icon on the item button, in place of the amiibo icon.
    pub icon: bool,
    pub flair: bool,
    /// Colour picks for single parts, by part id. A part not listed follows `colors`.
    pub parts: colors::Picks,
    /// A folder of WAV songs that join the music shuffle (see `music_pack`).
    pub custom_music: Option<PB>,
    /// Where encoded songs are kept: a folder per song folder under it. None keeps them in the
    /// song folder (`music_pack::CACHE`).
    pub music_cache: Option<PB>,
    /// The Ocarina of Time N64 ROM (NTSC 1.0) whose instruments play .otr/.o2r music packs.
    pub n64_rom: Option<PB>,
    /// Tracks picked by hand in the music editor: place key to track key (a game track's key or
    /// a pack song's name). A place picked keeps that track whatever the shuffle deals.
    pub music_picks: BM<String, String>,
    /// Tracks the music shuffle never deals: game track keys and pack song names. A hand pick of
    /// one still plays.
    pub music_blocked: BS<String>,
    /// Whether ordinary enemies start the battle music. Off keeps the area music playing through
    /// fights; mini-bosses and bosses keep theirs (see `battle_music`).
    pub battle_music: bool,
    /// Whether fanfares are heard. Off mutes their sound groups (see `silence::apply_fanfares`).
    pub fanfares: bool,
    /// Whether a small card names the song that starts playing in an area (see the core crate's
    /// `now_playing`). It needs music that the shuffle or the picks change.
    pub now_playing: bool,
}

/// A music event of an area and the title of the track it plays in this seed, for the song
/// card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub event: String,
    pub title: String,
}

impl Default for Cosmetics {
    fn default() -> Cosmetics {
        Cosmetics {
            music: Music::Off,
            sfx: Sfx::Off,
            colors: Colors::Off,
            seed: String::new(),
            title: true,
            icon: true,
            flair: false,
            parts: colors::Picks::new(),
            custom_music: None,
            music_cache: None,
            n64_rom: None,
            music_picks: BM::new(),
            music_blocked: BS::new(),
            battle_music: true,
            fanfares: true,
            now_playing: false,
        }
    }
}

impl Cosmetics {
    pub fn any(&self) -> bool {
        self.music != Music::Off || !self.music_picks.is_empty() || !self.battle_music || !self.fanfares || self.sfx != Sfx::Off || !colors::plan(self.colors, "", &self.parts).is_empty()
    }

    /// Whether anything in these cosmetics is drawn at random, so the cosmetic seed matters.
    pub fn rolls(&self) -> bool {
        let drawn = |i: &colors::Item| match colors::pick_of(i, &self.parts).0 {
            None => matches!(self.colors, Colors::Random | Colors::Shared),
            Some(p) => p == colors::Pick::Random && self.colors != Colors::Off,
        };
        self.music.shuffles() || self.sfx != Sfx::Off || colors::ITEMS.iter().any(drawn)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Theme,
    Boss,
    Battle,
    Fanfare,
}

fn kind(name: &str, s: Sort) -> Option<Kind> {
    if name.starts_with("BGM_Dm_") || UNSHUFFLED.contains(&name) || s == Sort::Kept {
        return None;
    }
    if s == Sort::Fanfare {
        return Some(Kind::Fanfare);
    }
    if name.starts_with("BGM_DungeonBoss") || name == "BGM_MiddleBoss" {
        return Some(Kind::Boss);
    }
    if name == "BGM_EnemyBattle" || name == "BGM_FishingBattle" {
        return Some(Kind::Battle);
    }
    Some(Kind::Theme)
}

fn asset_key(e: &Node, have: &dyn Fn(&str) -> bool) -> Option<String> {
    let nodes: &[Node] = e.get("Node")?.as_arr()?;
    let mut keys: Vec<&str> = Vec::new();
    for n in nodes {
        match n.get("Type").and_then(|t| t.as_str()) {
            Some("Fork") => return None,
            Some("Asset") => keys.push(n.get("Key")?.as_str()?),
            _ => {}
        }
    }
    if keys.len() == 1 {
        return Some(keys[0].to_string());
    }
    keys.iter().find(|k| !side(k) && have(k)).map(|k| k.to_string())
}

fn side(k: &str) -> bool {
    ["Intro", "Outro", "Pad", "Roar", "Demo"].iter().any(|w| k.contains(w))
}

type Event = (String, String, Kind, bool);

type Sorter<'a> = &'a dyn Fn(&str) -> Sort;

fn events(y: &Byml, have: &dyn Fn(&str) -> bool, loops: &dyn Fn(&str) -> bool, sort: Sorter) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    let Some(Node::Map(all)) = y.root.get("BGM") else {
        return out;
    };
    let one: BM<String, String> = one_track(all, have, sort);
    for (name, e) in all {
        let area: Option<(&str, bool)> = collapse::of(name).map(|(a, ambience)| (a.key, ambience));
        let (Some(k), Some(key)) = (kind(name, sort(user(name, e))), area.map(|a| a.0.to_string()).or_else(|| one.get(name).cloned()).or_else(|| asset_key(e, have))) else {
            continue;
        };
        if have(&key) {
            let gives: bool = !area.is_some_and(|a| a.1) && (k == Kind::Fanfare) != loops(&key);
            out.push((name.clone(), key, k, gives));
        }
    }
    out
}

fn one_track(all: &[(String, Node)], have: &dyn Fn(&str) -> bool, sort: Sorter) -> BM<String, String> {
    let mut by: BM<&str, Vec<(&str, &Node)>> = BM::new();
    for (name, e) in all.iter().filter(|(name, e)| kind(name, sort(user(name, e))).is_some()) {
        by.entry(user(name, e)).or_default().push((name, e));
    }
    let mut out: BM<String, String> = BM::new();
    for (shared, events) in by {
        if events.len() < 2 || events.iter().any(|x| x.0 == shared) {
            continue;
        }
        let Some(key) = events.iter().flat_map(|x| node_keys(x.1)).filter(|k| !side(k) && have(k)).min() else {
            continue;
        };
        out.extend(events.iter().map(|x| (x.0.to_string(), key.to_string())));
    }
    out
}

fn stems(e: &Node, have: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let nodes: &[Node] = e.get("Node")?.as_arr()?;
    let mut fork: bool = false;
    let mut keys: BS<String> = BS::new();
    for n in nodes {
        match n.get("Type").and_then(|t| t.as_str()) {
            Some("Fork") => fork = true,
            Some("Asset") => {
                keys.insert(n.get("Key")?.as_str()?.to_string());
            }
            _ => {}
        }
    }
    (fork && keys.len() > 1 && keys.iter().all(|k| have(k))).then(|| keys.into_iter().collect())
}

fn layered(y: &Byml, have: &dyn Fn(&str) -> bool, sort: Sorter) -> Vec<(String, Vec<String>, Kind)> {
    let mut out: Vec<(String, Vec<String>, Kind)> = Vec::new();
    let Some(Node::Map(all)) = y.root.get("BGM") else {
        return out;
    };
    let one: BM<String, String> = one_track(all, have, sort);
    for (name, e) in all.iter().filter(|(name, _)| !one.contains_key(name)) {
        if let (Some(k), Some(set)) = (kind(name, sort(user(name, e))), stems(e, have)) {
            out.push((name.clone(), set, k));
        }
    }
    out
}

fn slot(m: Music, k: Kind) -> u8 {
    match (m, k) {
        (Music::Anywhere, Kind::Fanfare) => 9,
        (Music::Anywhere, _) => 0,
        (_, k) => k as u8,
    }
}

/// Gives each of `from` one of `give`, using all of `give` before any repeats. The ones in
/// `first` are given out before the rest, while `from` lasts.
fn deal<T: Clone + Ord>(from: &BS<T>, give: &BS<T>, first: &BS<T>, rng: &mut Rng) -> BM<T, T> {
    let from: Vec<T> = from.iter().cloned().collect();
    let mut to: Vec<T> = Vec::with_capacity(from.len());
    if !first.is_empty() {
        let mut lead: Vec<T> = first.iter().cloned().collect();
        rng.shuffle(&mut lead);
        to.extend(lead.into_iter().take(from.len()));
    }
    let rest: Vec<T> = give.iter().filter(|g| !first.contains(g)).cloned().collect();
    let give: Vec<T> = if rest.is_empty() { give.iter().cloned().collect() } else { rest };
    while !give.is_empty() && to.len() < from.len() {
        let mut round: Vec<T> = give.clone();
        rng.shuffle(&mut round);
        to.extend(round.into_iter().take(from.len() - to.len()));
    }
    rng.shuffle(&mut to);
    for i in 0..to.len() {
        if to[i] != from[i] {
            continue;
        }
        if let Some(j) = (0..to.len()).find(|&j| to[j] != from[i] && to[i] != from[j]) {
            to.swap(i, j);
        } else if let Some(other) = give.iter().find(|g| **g != from[i]) {
            to[i] = other.clone();
        }
    }
    from.into_iter().zip(to).collect()
}

/// `deal` for fanfares: each place gets a fanfare that `fits` it (see
/// `music_places::fanfare_fits`), using all of `give` before any repeats where it can, and the
/// ones in `first` before the rest. The places with the fewest fanfares that fit are dealt
/// first; a place no other fanfare fits keeps its own.
fn deal_fit(from: &BS<String>, give: &BS<String>, first: &BS<String>, rng: &mut Rng, fits: &dyn Fn(&str, &str) -> bool) -> BM<String, String> {
    let mut places: Vec<String> = from.iter().cloned().collect();
    rng.shuffle(&mut places);
    places.sort_by_key(|p| give.iter().filter(|t| *t != p && fits(p, t)).count());
    let mut lead: Vec<String> = first.iter().cloned().collect();
    rng.shuffle(&mut lead);
    let mut rest: Vec<String> = give.iter().filter(|g| !first.contains(*g)).cloned().collect();
    rng.shuffle(&mut rest);
    let mut used: BS<String> = BS::new();
    let mut out: BM<String, String> = BM::new();
    for p in places {
        let ok = |t: &String| *t != p && fits(&p, t);
        let fresh: Option<String> = lead.iter().chain(rest.iter()).find(|t| !used.contains(*t) && ok(t)).cloned();
        let any: Vec<&String> = give.iter().filter(|t| ok(t)).collect();
        let pick: String = match fresh {
            Some(t) => t,
            None if !any.is_empty() => any[rng.below(any.len() as u64) as usize].clone(),
            None => p.clone(),
        };
        used.insert(pick.clone());
        out.insert(p, pick);
    }
    out
}

/// How long a fanfare plays, in seconds, when known: a game fanfare's from the place table.
pub type Seconds<'a> = &'a dyn Fn(&str) -> Option<f64>;

fn plan_layers(ev: &[(String, Vec<String>, Kind)], m: Music, rng: &mut Rng, loops: &dyn Fn(&str) -> bool) -> BM<String, BM<String, String>> {
    let mut by: BM<u8, (BS<Vec<String>>, BS<Vec<String>>)> = BM::new();
    for (name, set, k) in ev {
        let pool: &mut (BS<Vec<String>>, BS<Vec<String>>) = by.entry(slot(m, *k)).or_default();
        if collapse::of(name).is_none() {
            pool.0.insert(set.clone());
        }
        if set.iter().all(|key| loops(key)) {
            pool.1.insert(set.clone());
        }
    }
    let mut swap: BM<Vec<String>, Vec<String>> = BM::new();
    for (from, give) in by.into_values() {
        swap.extend(deal(&from, &give, &BS::new(), rng));
    }
    let mut out: BM<String, BM<String, String>> = BM::new();
    for (name, set, _) in ev.iter().filter(|x| collapse::of(&x.0).is_none()) {
        let Some(new) = swap.get(set).filter(|n| *n != set) else {
            continue;
        };
        let map: BM<String, String> = set.iter().enumerate().map(|(i, k)| (k.clone(), new[i % new.len()].clone())).collect();
        out.insert(name.clone(), map);
    }
    out
}

fn rewrite_layers(y: &mut Byml, to: &BM<String, BM<String, String>>) -> usize {
    let mut n: usize = 0;
    let Some(Node::Map(all)) = y.root.get_mut("BGM") else {
        return n;
    };
    for (name, e) in all.iter_mut() {
        let Some(map) = to.get(name) else {
            continue;
        };
        let Some(nodes) = e.get_mut("Node").and_then(|x| x.as_arr_mut()) else {
            continue;
        };
        for node in nodes.iter_mut() {
            if node.get("Type").and_then(|t| t.as_str()) != Some("Asset") {
                continue;
            }
            let Some(new) = node.get("Key").and_then(|k| k.as_str()).and_then(|k| map.get(k)).cloned() else {
                continue;
            };
            if node.set("Key", Node::Str(new)) {
                n += 1;
            }
        }
    }
    n
}

/// `extra` are pack songs: they join the themes, and each is given out before the game's tracks.
/// `picks` are places picked by hand (place key to track); they win over the deal. `blocked`
/// tracks are never dealt, unless a kind of track would have none left to deal. A fanfare place
/// is only dealt a fanfare that is not much longer than its own (`secs` gives the lengths).
#[allow(clippy::too_many_arguments)]
fn plan(ev: &[Event], m: Music, rng: &mut Rng, extra: &BS<String>, picks: &BM<String, String>, blocked: &BS<String>, secs: Seconds) -> BM<String, (String, String)> {
    let mut by: BM<u8, (BS<String>, BS<String>)> = BM::new();
    for (_, key, k, gives) in ev {
        let pool: &mut (BS<String>, BS<String>) = by.entry(slot(m, *k)).or_default();
        pool.0.insert(key.clone());
        if *gives {
            pool.1.insert(key.clone());
        }
    }
    // Pack songs join the themes, and fanfare songs the fanfares; each is given out first.
    let (fanfares, themes): (BS<String>, BS<String>) = extra.iter().filter(|n| !blocked.contains(*n)).cloned().partition(|n| music_pack::is_fanfare(n));
    let lead: BM<u8, BS<String>> = [(slot(m, Kind::Theme), themes), (slot(m, Kind::Fanfare), fanfares)].into_iter().filter(|x| !x.1.is_empty()).collect();
    for (s, xs) in &lead {
        if let Some(pool) = by.get_mut(s) {
            pool.1.extend(xs.iter().cloned());
        }
    }
    for pool in by.values_mut() {
        let open: BS<String> = pool.1.iter().filter(|t| !blocked.contains(*t)).cloned().collect();
        if !open.is_empty() {
            pool.1 = open;
        }
    }
    let mut swap: BM<String, String> = BM::new();
    if m.shuffles() {
        let fanfares: u8 = slot(m, Kind::Fanfare);
        let fits = |place: &str, track: &str| music_places::fanfare_fits(place, secs(track));
        for (s, (from, give)) in by {
            let first: BS<String> = lead.get(&s).cloned().unwrap_or_default();
            if s == fanfares {
                swap.extend(deal_fit(&from, &give, &first, rng, &fits));
            } else {
                swap.extend(deal(&from, &give, &first, rng));
            }
        }
    }
    for (place, track) in picks {
        if music_places::fits(place, track, extra) {
            swap.insert(place.clone(), track.clone());
        }
    }
    let mut out: BM<String, (String, String)> = BM::new();
    for (name, key, _, _) in ev {
        if let Some(n) = swap.get(key).filter(|n| *n != key) {
            out.insert(name.clone(), (key.clone(), n.clone()));
        }
    }
    out
}

fn rewrite(y: &mut Byml, to: &BM<String, (String, String)>) -> usize {
    let mut n: usize = 0;
    let Some(Node::Map(all)) = y.root.get_mut("BGM") else {
        return n;
    };
    for (name, e) in all.iter_mut() {
        let Some((old, new)) = to.get(name) else {
            continue;
        };
        let area: bool = collapse::of(name).is_some();
        let Some(nodes) = e.get_mut("Node").and_then(|x| x.as_arr_mut()) else {
            continue;
        };
        for node in nodes.iter_mut() {
            if node.get("Type").and_then(|t| t.as_str()) != Some("Asset") {
                continue;
            }
            let Some(k) = node.get("Key").and_then(|k| k.as_str()) else {
                continue;
            };
            if (k == old || (!area && !side(k))) && node.set("Key", Node::Str(new.clone())) {
                n += 1;
            }
        }
    }
    n
}

pub fn shuffle_music(y: &mut Byml, m: Music, seed: &str, have: &dyn Fn(&str) -> bool, loops: &dyn Fn(&str) -> bool, sort: Sorter) -> usize {
    shuffle_music_with(y, m, seed, have, loops, sort, &BS::new(), &BM::new(), &BS::new(), &music_places::fanfare_seconds)
}

/// A whole shuffle for the music editor, from the place table: every place and the track it
/// gets (its own when it keeps it). `songs` are pack song names; `blocked` tracks are not
/// dealt. Off rolls as grouped.
pub fn roll_music(m: Music, seed: &str, songs: &BS<String>, blocked: &BS<String>) -> BM<String, String> {
    let m: Music = if m.shuffles() { m } else { Music::Grouped };
    let kind_of = |k: &str| match k {
        "boss" => Kind::Boss,
        "battle" => Kind::Battle,
        "fanfare" => Kind::Fanfare,
        _ => Kind::Theme,
    };
    let ev: Vec<Event> = music_places::SPOTS.iter().map(|s| (s.key.to_string(), s.key.to_string(), kind_of(s.kind), s.gives)).collect();
    let mut rng: Rng = Rng::from_text(&format!("{seed} music {}", m.id()));
    let to: BM<String, (String, String)> = plan(&ev, m, &mut rng, songs, &BM::new(), blocked, &music_places::fanfare_seconds);
    music_places::SPOTS.iter().map(|s| (s.key.to_string(), to.get(s.key).map_or(s.key.to_string(), |x| x.1.clone()))).collect()
}

/// The music shuffle with pack songs (`extra`) in the themes pool and the editor's `picks`.
/// With the shuffle off, only the picks move. `blocked` tracks are not dealt.
#[allow(clippy::too_many_arguments)]
pub fn shuffle_music_with(y: &mut Byml, m: Music, seed: &str, have: &dyn Fn(&str) -> bool, loops: &dyn Fn(&str) -> bool, sort: Sorter, extra: &BS<String>, picks: &BM<String, String>, blocked: &BS<String>, secs: Seconds) -> usize {
    if m == Music::Silent || (!m.shuffles() && picks.is_empty()) {
        return 0;
    }
    let ev: Vec<Event> = events(y, have, loops, sort);
    let mut rng: Rng = Rng::from_text(&format!("{seed} music {}", m.id()));
    let to: BM<String, (String, String)> = plan(&ev, m, &mut rng, extra, picks, blocked, secs);
    if !m.shuffles() {
        return rewrite(y, &to);
    }
    let lay: Vec<(String, Vec<String>, Kind)> = layered(y, have, sort);
    let sets: BM<String, BM<String, String>> = plan_layers(&lay, m, &mut rng, loops);
    rewrite(y, &to) + rewrite_layers(y, &sets)
}

const SEED_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// A new cosmetic seed, different on every call: eight letters and digits.
pub fn fresh_seed() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(if cfg!(target_os = "wasi") { 0 } else { std::process::id() });
    let mut rng: Rng = Rng::from_seed(h.finish());
    (0..8).map(|_| SEED_CHARS[rng.below(SEED_CHARS.len() as u64) as usize] as char).collect()
}

/// Applies the cosmetics. An empty cosmetic seed draws a new one for this build, so each
/// build gets new music and colours; the notes name it so it can be typed in to repeat them.
pub fn apply(mod_root: &P, romfs: &P, c: &Cosmetics) -> Res<Vec<String>> {
    apply_heard(mod_root, romfs, c).map(|x| x.0)
}

/// `apply`, also returning the area music events and the titles they play, for the song card.
/// The list is empty when the music is left as it is or turned off.
pub fn apply_heard(mod_root: &P, romfs: &P, c: &Cosmetics) -> Res<(Vec<String>, Vec<Heard>)> {
    let given: &str = c.seed.trim();
    let text: String = if given.is_empty() { fresh_seed() } else { given.to_string() };
    let (mut notes, heard): (Vec<String>, Vec<Heard>) = apply_music(mod_root, romfs, c, &text)?;
    if !c.battle_music && c.music != Music::Silent {
        notes.extend(crate::battle_music::apply(mod_root, &mut Romfs::open(romfs)?)?);
    }
    if !c.fanfares && c.music != Music::Silent {
        notes.extend(silence::apply_fanfares(mod_root, &mut Romfs::open(romfs)?)?);
    }
    notes.extend(sfx::apply(mod_root, romfs, c.sfx, &text)?);
    notes.extend(colors::apply(mod_root, romfs, c.colors, &c.parts, &text)?);
    if c.rolls() && given.is_empty() {
        notes.push(format!("Cosmetic seed: {text}. Type it in the Cosmetic seed box to build these music and colors again."));
    }
    Ok((notes, heard))
}

/// The area music events and the title of what each plays: a pack song's own title, or the
/// game track's (see `music_places::title`). Battle, boss and fanfare events are left out, as
/// they come and go within an area.
fn heard_of(old: &Byml, ev: &[Event], want: &BM<(String, String), String>, pack: Option<&music_pack::Pack>) -> Vec<Heard> {
    let mut out: Vec<Heard> = Vec::new();
    for (name, key, _, _) in ev.iter().filter(|e| e.2 == Kind::Theme) {
        let Some(e) = old.root.get("BGM").and_then(|b| b.get(name)) else {
            continue;
        };
        let track: &str = want.get(&(user(name, e).to_string(), key.clone())).map_or(key.as_str(), |t| t.as_str());
        let title: String = match pack {
            Some(p) if track.starts_with(music_pack::PREFIX) => p.title(track).to_string(),
            _ => music_places::title(track),
        };
        out.push(Heard { event: name.clone(), title });
    }
    out
}

fn user<'a>(name: &'a str, e: &'a Node) -> &'a str {
    e.get("SLinkUserName").and_then(|u| u.as_str()).unwrap_or(name)
}

fn node_keys(e: &Node) -> impl Iterator<Item = &str> {
    e.get("Node").and_then(|n| n.as_arr()).unwrap_or(&[]).iter().filter_map(|n| n.get("Key").and_then(|k| k.as_str()))
}

pub fn moves(old: &Byml, new: &Byml) -> BM<(String, String), String> {
    let mut out: BM<(String, String), String> = BM::new();
    let (Some(Node::Map(a)), Some(Node::Map(b))) = (old.root.get("BGM"), new.root.get("BGM")) else {
        return out;
    };
    let owned: BS<(&str, &str)> = a.iter().filter(|(name, e)| user(name, e) == name).flat_map(|(name, e)| node_keys(e).map(move |k| (name.as_str(), k))).collect();
    for ((name, e), (_, f)) in a.iter().zip(b.iter()) {
        let by: &str = user(name, e);
        let (Some(x), Some(y)) = (e.get("Node").and_then(|n| n.as_arr()), f.get("Node").and_then(|n| n.as_arr())) else {
            continue;
        };
        for (p, q) in x.iter().zip(y.iter()) {
            let (Some(k), Some(n)) = (p.get("Key").and_then(|v| v.as_str()), q.get("Key").and_then(|v| v.as_str())) else {
                continue;
            };
            if k != n && (by == name || !owned.contains(&(by, k))) {
                out.insert((by.to_string(), k.to_string()), n.to_string());
            }
        }
    }
    out
}

const HEAD: usize = 0x50;

fn looping(head: &[u8]) -> bool {
    head.len() == HEAD && head.starts_with(b"BWAV") && head[0x4C..] != [0xFF; 4]
}

struct Streams {
    rf: Romfs,
    seen: RefCell<BM<String, (bool, bool)>>,
    bad: RefCell<Option<E>>,
}

impl Streams {
    fn new(rf: Romfs) -> Streams {
        Streams { rf, seen: RefCell::new(BM::new()), bad: RefCell::new(None) }
    }

    fn look(&self, k: &str) -> Res<(bool, bool)> {
        let f: String = format!("{STREAM}/{k}.bwav");
        if !self.rf.has(&f)? {
            return Ok((false, false));
        }
        Ok((true, looping(&self.rf.head(&f, HEAD)?)))
    }

    fn of(&self, k: &str) -> (bool, bool) {
        if let Some(x) = self.seen.borrow().get(k) {
            return *x;
        }
        let x: (bool, bool) = self.look(k).unwrap_or_else(|e| {
            self.bad.borrow_mut().get_or_insert(e);
            (false, false)
        });
        self.seen.borrow_mut().insert(k.to_string(), x);
        x
    }

    fn has(&self, k: &str) -> bool {
        self.of(k).0
    }

    fn loops(&self, k: &str) -> bool {
        self.of(k).1
    }

    fn check(&self) -> Res<()> {
        self.bad.borrow_mut().take().map_or(Ok(()), Err)
    }
}

fn put(mod_root: &P, rel: &str, data: &[u8]) -> Res<()> {
    let out: PB = mod_root.join("romfs").join(rel);
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&out, data)?;
    Ok(())
}

fn one_node(link: &Link, raw: &[u8], old: &Byml, loops: &dyn Fn(&str) -> bool) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (a, _) in collapse::areas() {
        for &event in a.events {
            let Some(e) = old.root.get("BGM").and_then(|b| b.get(event)) else {
                continue;
            };
            let heard: Option<String> = link.calls_of(user(event, e)).into_iter().find(|c| c.key == a.key).and_then(|c| link.asset(raw, c));
            if heard.is_some_and(|h| h != a.key && loops(&h)) {
                out.push(event);
            }
        }
    }
    out
}

/// A place the music editor lists: a track slot the shuffle can move, the kind of track it
/// takes, whether its own track can be given to other places, and the events that play it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: String,
    pub kind: &'static str,
    pub gives: bool,
    pub events: Vec<String>,
}

fn kind_id(k: Kind) -> &'static str {
    match k {
        Kind::Theme => "theme",
        Kind::Boss => "boss",
        Kind::Battle => "battle",
        Kind::Fanfare => "fanfare",
    }
}

/// Every place the music shuffle moves, read from the game files, sorted by key.
pub fn places_of(romfs: &P) -> Res<Vec<Place>> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let old: Byml = rf.read_byml(BGM_FILE)?;
    let streams: Streams = Streams::new(rf.again()?);
    let have = |k: &str| streams.has(k);
    let loops = |k: &str| streams.loops(k);
    let raw: Vec<u8> = rf.zs.decompress(&rf.read(SLINK)?)?;
    let link: Link = Link::read(&raw)?;
    let sorts: Sorts = Sorts::read(&link, &raw, &rf.read_byml(silence::GROUP_FILE)?, &loops);
    let ev: Vec<Event> = events(&old, &have, &loops, &|u| sorts.of(u));
    streams.check()?;
    let mut by: BM<String, Place> = BM::new();
    for (name, key, k, gives) in ev {
        let p: &mut Place = by.entry(key.clone()).or_insert_with(|| Place { key, kind: kind_id(k), gives: false, events: Vec::new() });
        p.gives |= gives;
        p.events.push(name);
    }
    Ok(by.into_values().collect())
}

fn custom_note(pack: &music_pack::Pack, want: &BM<(String, String), String>, blocked: &BS<String>) -> String {
    let mut at: BM<&str, BS<String>> = BM::new();
    for ((_, key), song) in want {
        if song.starts_with(music_pack::PREFIX) {
            at.entry(song.as_str()).or_default().insert(key.trim_start_matches("BGM_").to_string());
        }
    }
    let list: Vec<String> = at.iter().map(|(song, keys)| format!("{} in {}", pack.source(song), keys.iter().cloned().collect::<Vec<_>>().join(", "))).collect();
    let off: usize = pack.songs.iter().filter(|s| blocked.contains(&s.name) && !at.contains_key(s.name.as_str())).count();
    let left: usize = pack.songs.len() - at.len() - off;
    let mut why: Vec<String> = Vec::new();
    if left > 0 {
        why.push(format!("{left} had no place left this time"));
    }
    if off > 0 {
        why.push(format!("{off} are blocked"));
    }
    format!(
        "Custom music: {} of your {} songs play in this seed{}: {}.",
        at.len(),
        pack.songs.len(),
        if why.is_empty() { String::new() } else { format!(" ({})", why.join("; ")) },
        list.join("; ")
    )
}

fn write_table(mod_root: &P, rf: &mut Romfs, events: &[&str]) -> Res<()> {
    let z: Vec<u8> = rf.read(BGM_FILE)?;
    let old: Vec<u8> = rf.zs.decompress(&z)?;
    let mut y: Byml = Byml::parse(&old)?;
    for event in events {
        collapse::collapse(&mut y, event)?;
    }
    let new: Vec<u8> = y.write()?;
    put(mod_root, BGM_FILE, &zs::compress_raw(&new, zs::dict_of(&z))?)?;
    grow_rows(mod_root, rf, &[(BGM_FILE, old.len(), new.len())])
}

/// Raises the mod's size table rows of files that grew: (path, game size, new size).
fn grow_rows(mod_root: &P, rf: &mut Romfs, rows: &[(&str, usize, usize)]) -> Res<()> {
    let at: PB = mod_root.join("romfs").join(rsizetable::TABLE_PATH);
    let mut t: Rst = match fs::read(&at) {
        Ok(b) if !b.is_empty() => Rst::parse(&rf.zs.decompress(&b)?)?,
        _ => rsizetable::load(rf)?,
    };
    for (path, old, new) in rows {
        if t.grow(path, *old as u64, *new as u64, MARGIN)?.is_none() {
            return Err(E::Msg(format!("music: the size table has no entry for {path}")));
        }
    }
    put(mod_root, rsizetable::TABLE_PATH, &t.to_zs()?)
}

fn apply_music(mod_root: &P, romfs: &P, c: &Cosmetics, text: &str) -> Res<(Vec<String>, Vec<Heard>)> {
    let mut notes: Vec<String> = Vec::new();
    if c.custom_music.is_some() && c.music == Music::Silent {
        return Err(E::Format("custom music cannot play with No Music: pick another Music shuffle, or clear the custom music folder"));
    }
    if c.music == Music::Off && c.music_picks.iter().all(|(p, t)| p == t) {
        return Ok((notes, Vec::new()));
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    if c.music == Music::Silent {
        return Ok((silence::apply(mod_root, &mut rf)?, Vec::new()));
    }
    let mut pack: Option<music_pack::Pack> = match &c.custom_music {
        Some(dir) => {
            let cache: PB = match &c.music_cache {
                Some(root) => music_pack::cache_dir(root, dir),
                None => dir.join(music_pack::CACHE),
            };
            let (p, n): (music_pack::Pack, Vec<String>) = music_pack::scan(dir, &cache, c.n64_rom.as_deref(), &mut rf)?;
            notes.extend(n);
            Some(p)
        }
        None => None,
    };
    // A blocked song is never dealt, and a song nothing picks needs no place in the pool.
    let picked: BS<&String> = c.music_picks.values().collect();
    let mut extra: BS<String> = pack.as_ref().map(|p| p.names()).unwrap_or_default();
    extra.retain(|n| !c.music_blocked.contains(n) || picked.contains(n));
    // Muted fanfares need no songs. Otherwise the fanfare songs a deal may give are made first,
    // so the deal knows how long each plays and gives short fanfare places only short ones.
    if !c.fanfares {
        extra.retain(|n| !music_pack::is_fanfare(n));
    } else if let (Some(p), true) = (pack.as_mut(), c.music.shuffles()) {
        let fanfares: BS<String> = p.fanfares().intersection(&extra).cloned().collect();
        if !fanfares.is_empty() {
            let (failed, n): (BS<String>, Vec<String>) = music_pack::make(p, &fanfares, &mut rf)?;
            notes.extend(n);
            extra.retain(|x| !failed.contains(x));
        }
    }
    let old: Byml = rf.read_byml(BGM_FILE)?;
    let streams: Streams = Streams::new(rf.again()?);
    let z: Vec<u8> = rf.read(SLINK)?;
    let mut raw: Vec<u8> = rf.zs.decompress(&z)?;
    let game_len: usize = raw.len();
    let mut link: Link = Link::read(&raw)?;
    let sorts: Sorts = Sorts::read(&link, &raw, &rf.read_byml(silence::GROUP_FILE)?, &|k: &str| streams.loops(k));
    // Songs are encoded only once a shuffle uses them. If one cannot be made, the shuffle is
    // dealt again from the songs the cache now holds, so the second deal encodes nothing new.
    let (want, used): (BM<(String, String), String>, BS<String>) = loop {
        let mut y: Byml = old.clone();
        let have = |k: &str| extra.contains(k) || streams.has(k);
        let loops = |k: &str| (extra.contains(k) && !music_pack::is_fanfare(k)) || streams.loops(k);
        let secs = |k: &str| pack.as_ref().filter(|_| k.starts_with(music_pack::PREFIX)).and_then(|p| p.seconds(k)).or_else(|| music_places::fanfare_seconds(k));
        shuffle_music_with(&mut y, c.music, text, &have, &loops, &|u| sorts.of(u), &extra, &c.music_picks, &c.music_blocked, &secs);
        let want: BM<(String, String), String> = moves(&old, &y);
        let used: BS<String> = want.values().filter(|n| extra.contains(*n)).cloned().collect();
        let Some(p) = pack.as_mut() else {
            break (want, used);
        };
        let (failed, n): (BS<String>, Vec<String>) = music_pack::make(p, &used, &mut rf)?;
        notes.extend(n);
        if failed.is_empty() {
            break (want, used);
        }
        extra = p.made();
        extra.retain(|x| !failed.contains(x) && (!c.music_blocked.contains(x) || picked.contains(x)));
    };
    if !used.is_empty() {
        music_pack::add_names(&mut raw, &mut link, &used)?;
    }
    let n: usize = link.retarget(&mut raw, &want)?;
    streams.check()?;
    if n == 0 && !c.music.shuffles() {
        notes.push("Music is not shuffled, and none of the music picks could be used.".to_string());
        return Ok((notes, Vec::new()));
    }
    if n == 0 {
        return Err(E::Format("the music table has no track this shuffle can move"));
    }
    let steady: Vec<&str> = one_node(&link, &raw, &old, &|k: &str| (extra.contains(k) && !music_pack::is_fanfare(k)) || streams.loops(k));
    let heard: Vec<Heard> = heard_of(
        &old,
        &events(&old, &|k: &str| extra.contains(k) || streams.has(k), &|k: &str| (extra.contains(k) && !music_pack::is_fanfare(k)) || streams.loops(k), &|u| sorts.of(u)),
        &want,
        pack.as_ref(),
    );
    streams.check()?;
    put(mod_root, SLINK, &zs::compress_raw(&raw, zs::dict_of(&z))?)?;
    write_table(mod_root, &mut rf, &steady)?;
    if let Some(p) = &pack {
        let (bank_old, bank_new): (usize, usize) = music_pack::write_bank(mod_root, &mut rf, p, &used)?;
        grow_rows(mod_root, &mut rf, &[(SLINK, game_len, raw.len()), (music_pack::bank::BARS, bank_old, bank_new)])?;
        if !used.is_empty() {
            let (linked, copied, bytes): (usize, usize, u64) = music_pack::bundle(p, &used, mod_root)?;
            notes.push(music_pack::bundle_note(linked, copied, bytes));
        }
    }
    let pack: Option<music_pack::Pack> = pack;
    let unfit: Vec<&String> = c.music_picks.iter().filter(|(p, t)| !music_places::fits(p, t, &extra)).map(|(p, _)| p).collect();
    if !unfit.is_empty() {
        let names: Vec<String> = unfit.iter().map(|p| music_places::spot(p).map_or(p.to_string(), |s| s.label.to_string())).collect();
        let to: &str = if c.music.shuffles() { "left to the shuffle" } else { "not used" };
        notes.push(format!("Music picks {to}, as their track is not available: {}.", names.join(", ")));
    }
    if !c.music.shuffles() {
        let picked: usize = c.music_picks.iter().filter(|(p, t)| p != t && music_places::fits(p, t, &extra)).count();
        notes.insert(0, format!("Music is not shuffled; {picked} places play the tracks picked for them."));
        if let Some(p) = &pack {
            notes.push(custom_note(p, &want, &c.music_blocked));
        }
        return Ok((notes, heard));
    }
    notes.insert(0, format!(
        "Music is shuffled {}. {n} music tracks moved. Fanfares trade only with fanfares that are not much longer than their own. Cutscene music keeps its own tracks. {} area themes that were built from several parts now play one looping track without restarting; those that are quiet at night stay quiet.",
        if c.music == Music::Grouped { "within each kind of track" } else { "across all tracks" },
        steady.len()
    ));
    if let Some(p) = &pack {
        notes.push(custom_note(p, &want, &c.music_blocked));
    }
    Ok((notes, heard))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_loops(file: &P) -> bool {
        fs::read(file).is_ok_and(|b| looping(&b[..b.len().min(HEAD)]))
    }

    fn ev(name: &str, key: &str) -> (String, Node) {
        let asset: Node = Node::Map(vec![("Key".to_string(), Node::Str(key.to_string())), ("Type".to_string(), Node::Str("Asset".to_string()))]);
        let start: Node = Node::Map(vec![("Type".to_string(), Node::Str("Start".to_string()))]);
        (name.to_string(), Node::Map(vec![("Node".to_string(), Node::Arr(vec![start, asset]))]))
    }

    fn table(rows: &[(&str, &str)]) -> Byml {
        let all: Vec<(String, Node)> = rows.iter().map(|r| ev(r.0, r.1)).collect();
        Byml { root: Node::Map(vec![("BGM".to_string(), Node::Map(all))]), version: 7, big: false }
    }

    fn keys(y: &Byml) -> BM<String, String> {
        let mut out: BM<String, String> = BM::new();
        if let Some(Node::Map(all)) = y.root.get("BGM") {
            for (n, e) in all {
                out.insert(n.clone(), asset_key(e, &|_| true).unwrap());
            }
        }
        out
    }

    const FANFARES: [&str; 6] = ["BGM_MedalGet", "BGM_GameOver", "BGM_HeartGet", "BGM_ItemGet_Large", "BGM_ItemGet_Medium", "BGM_ItemGet_Small"];

    fn fan(user: &str) -> Sort {
        if FANFARES.contains(&user) {
            Sort::Fanfare
        } else {
            Sort::Music
        }
    }

    fn loop_unless_fanfare(k: &str) -> bool {
        !FANFARES.contains(&k)
    }

    const ROWS: [(&str, &str); 8] = [
        ("BGM_ForestTemple", "BGM_ForestTemple"),
        ("BGM_ShadowTemple", "BGM_ShadowTemple"),
        ("BGM_WaterTemple", "BGM_WaterTemple"),
        ("BGM_GoronCity", "BGM_GoronCity"),
        ("BGM_EnemyBattle", "BGM_EnemyBattle"),
        ("BGM_MiddleBoss", "BGM_MiddleBoss"),
        ("BGM_MedalGet", "BGM_MedalGet"),
        ("BGM_GameOver", "BGM_GameOver"),
    ];

    #[test]
    fn grouped_music_only_trades_tracks_of_the_same_kind() {
        let mut y: Byml = table(&ROWS);
        let n: usize = (0..40).map(|i| shuffle_music(&mut y, Music::Grouped, &format!("s{i}"), &|_| true, &loop_unless_fanfare, &fan)).find(|n| *n > 0).unwrap_or(0);
        assert!(n > 0);
        let k: BM<String, String> = keys(&y);
        assert_eq!(k["BGM_MedalGet"], "BGM_GameOver");
        assert_eq!(k["BGM_GameOver"], "BGM_GameOver", "the Medallion fanfare is too long for Game Over");
        assert_eq!(k["BGM_EnemyBattle"], "BGM_EnemyBattle");
        assert_eq!(k["BGM_MiddleBoss"], "BGM_MiddleBoss");
        let mut themes: Vec<&String> = ["BGM_ForestTemple", "BGM_ShadowTemple", "BGM_WaterTemple", "BGM_GoronCity"].iter().map(|n| &k[*n]).collect();
        themes.sort();
        assert_eq!(themes, vec!["BGM_ForestTemple", "BGM_GoronCity", "BGM_ShadowTemple", "BGM_WaterTemple"]);
    }

    #[test]
    fn anywhere_music_mixes_boss_battle_and_themes_but_not_jingles() {
        let mut moved: bool = false;
        for s in 0..20 {
            let mut y: Byml = table(&ROWS);
            shuffle_music(&mut y, Music::Anywhere, &format!("seed {s}"), &|_| true, &loop_unless_fanfare, &fan);
            let k: BM<String, String> = keys(&y);
            assert_eq!(k["BGM_MedalGet"], "BGM_GameOver");
            for (name, _) in ROWS.iter().filter(|r| !FANFARES.contains(&r.0)) {
                assert!(!FANFARES.contains(&k[*name].as_str()), "{name} {}", k[*name]);
            }
            moved |= k["BGM_EnemyBattle"] != "BGM_EnemyBattle";
        }
        assert!(moved);
    }

    #[test]
    fn the_same_seed_gives_the_same_music_and_off_changes_nothing() {
        let mut a: Byml = table(&ROWS);
        let mut b: Byml = table(&ROWS);
        shuffle_music(&mut a, Music::Grouped, "same", &|_| true, &|_| true, &fan);
        shuffle_music(&mut b, Music::Grouped, "same", &|_| true, &|_| true, &fan);
        assert_eq!(a, b);
        let mut c: Byml = table(&ROWS);
        assert_eq!(shuffle_music(&mut c, Music::Off, "same", &|_| true, &|_| true, &fan), 0);
        assert_eq!(c, table(&ROWS));
        assert_eq!(shuffle_music(&mut c, Music::Silent, "same", &|_| true, &|_| true, &fan), 0);
        assert_eq!(c, table(&ROWS));
    }

    #[test]
    fn cutscene_events_and_tracks_without_a_stream_file_are_left_alone() {
        let rows: [(&str, &str); 4] = [("BGM_Dm_HrlField_0030", "BGM_Kaepora"), ("BGM_ForestTemple", "BGM_ForestTemple"), ("BGM_ShadowTemple", "BGM_ShadowTemple"), ("BGM_WaterTemple", "BGM_WaterTemple")];
        let mut y: Byml = table(&rows);
        shuffle_music(&mut y, Music::Grouped, "s", &|k| k != "BGM_WaterTemple", &|_| true, &fan);
        let k: BM<String, String> = keys(&y);
        assert_eq!(k["BGM_Dm_HrlField_0030"], "BGM_Kaepora");
        assert_eq!(k["BGM_WaterTemple"], "BGM_WaterTemple");
    }

    #[test]
    fn events_that_share_a_track_keep_sharing_it() {
        let rows: [(&str, &str); 4] = [("BGM_DungeonBoss", "BGM_DungeonBoss"), ("BGM_DungeonBoss_KotakeKoume", "BGM_DungeonBoss"), ("BGM_MiddleBoss", "BGM_MiddleBoss"), ("BGM_DungeonBoss_Dinasour", "BGM_DungeonBoss_Dinasour")];
        for s in 0..10 {
            let mut y: Byml = table(&rows);
            shuffle_music(&mut y, Music::Grouped, &format!("s{s}"), &|_| true, &|_| true, &fan);
            let k: BM<String, String> = keys(&y);
            assert_eq!(k["BGM_DungeonBoss"], k["BGM_DungeonBoss_KotakeKoume"]);
        }
    }

    #[test]
    fn fanfares_trade_with_fanfares_and_a_shared_intro_is_never_moved() {
        assert_eq!(kind("BGM_ReadRiddle", Sort::Fanfare), Some(Kind::Fanfare));
        assert_eq!(kind("BGM_SleepInBed", Sort::Kept), None);
        assert_eq!(kind("BGM_Dm_TimeTemple_0030_Jingle", Sort::Fanfare), None);
        assert_eq!(kind("BGM_ReadRiddle", Sort::Music), Some(Kind::Theme));
        let with_intro = |name: &str, key: &str| -> (String, Node) {
            let (n, mut e): (String, Node) = ev(name, key);
            let intro: Node = Node::Map(vec![("Key".to_string(), Node::Str("BGM_ItemGet_Intro".to_string())), ("Type".to_string(), Node::Str("Asset".to_string()))]);
            if let Some(Node::Arr(v)) = e.get_mut("Node") {
                v.push(intro);
            }
            (n, e)
        };
        for s in 0..20 {
            let all: Vec<(String, Node)> = vec![with_intro("BGM_HeartGet", "BGM_HeartGet"), with_intro("BGM_ItemGet_Large", "BGM_ItemGet_Large"), with_intro("BGM_ItemGet_Medium", "BGM_ItemGet_Medium"), ev("BGM_ForestTemple", "BGM_ForestTemple")];
            let y: Byml = Byml { root: Node::Map(vec![("BGM".to_string(), Node::Map(all))]), version: 7, big: false };
            for m in [Music::Grouped, Music::Anywhere] {
                let mut z: Byml = y.clone();
                shuffle_music(&mut z, m, &format!("f{s}"), &|_| true, &loop_unless_fanfare, &fan);
                let Some(Node::Map(all)) = z.root.get("BGM") else {
                    panic!();
                };
                for (name, e) in all.iter().take(3) {
                    let nodes: &[Node] = e.get("Node").unwrap().as_arr().unwrap();
                    assert_eq!(nodes[2].get("Key").unwrap().as_str(), Some("BGM_ItemGet_Intro"), "{name}");
                    let body: &str = nodes[1].get("Key").unwrap().as_str().unwrap();
                    assert!(FANFARES.contains(&body) && body != name, "{} {name} {body}", m.id());
                }
            }
        }
    }

    #[test]
    fn the_modes_parse_and_round_trip_their_ids() {
        for m in [Music::Off, Music::Grouped, Music::Anywhere, Music::Silent] {
            assert_eq!(Music::parse(m.id()), Some(m));
        }
        assert_eq!(Music::parse("loud"), None);
        let quiet: Cosmetics = Cosmetics { music: Music::Silent, ..Cosmetics::default() };
        assert!(quiet.any() && !quiet.rolls());
        assert!(!Cosmetics::default().any());
        let mut c: Cosmetics = Cosmetics::default();
        c.parts.insert("boots".into(), colors::Pick::Rgb([1, 2, 3]));
        assert!(!c.any() && !c.rolls(), "picks do nothing outside the custom mode");
        c.colors = Colors::Custom;
        assert!(c.any() && !c.rolls());
        c.parts.insert("boots".into(), colors::Pick::Random);
        assert!(c.any() && c.rolls());
    }

    #[test]
    fn a_fresh_cosmetic_seed_is_new_each_time_and_easy_to_type() {
        let a: String = fresh_seed();
        let b: String = fresh_seed();
        assert_ne!(a, b);
        assert_eq!(a.len(), 8);
        assert!(a.bytes().all(|x| SEED_CHARS.contains(&x)));
    }

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_var().map(PB::from).ok()?;
        p.join("Pack").join("ZsDic.pack.zs").is_file().then_some(p)
    }

    fn sorts_of(rf: &mut Romfs, top: &P) -> Sorts {
        let raw: Vec<u8> = rf.read_zs(SLINK).unwrap();
        let link: Link = Link::read(&raw).unwrap();
        Sorts::read(&link, &raw, &rf.read_byml(silence::GROUP_FILE).unwrap(), &|k| file_loops(&top.join(format!("{k}.bwav"))))
    }

    #[test]
    fn a_real_shuffle_names_the_track_each_area_event_plays() {
        let Some(root) = real() else {
            return;
        };
        let out: PB = std::env::temp_dir().join(format!("ootrr_music_heard_{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        let c: Cosmetics = Cosmetics { music: Music::Grouped, seed: "heard".to_string(), ..Cosmetics::default() };
        let (_, heard): (Vec<String>, Vec<Heard>) = apply_heard(&out, &root, &c).unwrap();
        let themes: BS<String> = places_of(&root).unwrap().into_iter().filter(|p| p.kind == "theme").flat_map(|p| p.events).collect();
        let named: BS<String> = heard.iter().map(|h| h.event.clone()).collect();
        assert_eq!(named, themes, "every area event and nothing else");
        let titles: BS<String> = music_places::SPOTS.iter().map(|s| music_places::title(s.key)).collect();
        assert!(heard.iter().all(|h| titles.contains(&h.title)), "game tracks take their titles");
        let kokiri: &Heard = heard.iter().find(|h| h.event == "BGM_KokiriForest").unwrap();
        assert_ne!(kokiri.title, "Kokiri Forest", "the shuffle moved the Kokiri Forest music");
        let off: Cosmetics = Cosmetics { music: Music::Off, ..Cosmetics::default() };
        assert!(apply_heard(&out, &root, &off).unwrap().1.is_empty(), "music left alone names nothing");
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn the_real_link_plays_the_shuffled_tracks_and_two_seeds_differ() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let old: Byml = rf.read_byml(BGM_FILE).unwrap();
        let vanilla: Vec<u8> = rf.read_zs(SLINK).unwrap();
        let bars: Vec<u8> = rf.read_zs("Sound/Resource/BGM_Static.bars.zs").unwrap();
        let in_bank: BS<u32> = sfx::entries(&bars).unwrap().into_iter().map(|e| e.0).collect();
        let top: PB = root.join(STREAM);
        let sorts: Sorts = sorts_of(&mut rf, &top);
        let mut outs: Vec<Vec<u8>> = Vec::new();
        for text in ["first", "second"] {
            let out: PB = std::env::temp_dir().join(format!("ootrr_music_{}_{text}", std::process::id()));
            let _ = fs::remove_dir_all(&out);
            let c: Cosmetics = Cosmetics { music: Music::Grouped, seed: text.to_string(), ..Cosmetics::default() };
            let notes: Vec<String> = apply(&out, &root, &c).unwrap();
            assert!(notes[0].contains("music tracks moved"), "{notes:?}");
            assert!(out.join("romfs").join(BGM_FILE).is_file());
            assert!(out.join("romfs").join(crate::rsizetable::TABLE_PATH).is_file());
            let raw: Vec<u8> = rf.zs.decompress(&fs::read(out.join("romfs").join(SLINK)).unwrap()).unwrap();
            assert_eq!(raw.len(), vanilla.len());
            let mut y: Byml = old.clone();
            shuffle_music(&mut y, Music::Grouped, text, &|k| top.join(format!("{k}.bwav")).is_file(), &|k| file_loops(&top.join(format!("{k}.bwav"))), &|u| sorts.of(u));
            let want: BM<(String, String), String> = moves(&old, &y);
            let link: Link = Link::read(&raw).unwrap();
            let before: Link = Link::read(&vanilla).unwrap();
            let (mut moved, mut kept): (usize, usize) = (0, 0);
            let bgm: BS<u32> = match old.root.get("BGM") {
                Some(Node::Map(m)) => m.iter().map(|e| crate::rsizetable::hash(&e.0)).collect(),
                _ => BS::new(),
            };
            for (c, d) in link.calls.iter().zip(before.calls.iter()).filter(|x| bgm.contains(&x.0.user)) {
                let (now, was): (String, String) = (link.asset(&raw, c).unwrap_or_default(), before.asset(&vanilla, d).unwrap_or_default());
                if now != was {
                    moved += 1;
                    assert!(in_bank.contains(&crate::rsizetable::hash(&now)), "{now}");
                    let sharing: BS<u32> = link.calls.iter().filter(|x| x.block == c.block).map(|x| x.user).collect();
                    let users: Vec<&String> = want.iter().filter(|((u, k), n)| sharing.contains(&crate::rsizetable::hash(u)) && *k == c.key && **n == now).map(|x| &x.0 .0).collect();
                    assert!(!users.is_empty(), "{} {now}", c.key);
                } else if want.keys().any(|(u, k)| crate::rsizetable::hash(u) == c.user && *k == c.key) {
                    kept += 1;
                }
            }
            println!("{text}: {moved} calls play another track, {kept} wanted moves left out because a shared call disagrees");
            assert!(moved >= 70, "{moved}");
            let diff: usize = raw.iter().zip(vanilla.iter()).filter(|(a, b)| a != b).count();
            assert!(diff <= moved * 8);
            let kokiri: Vec<String> = link.calls_of("BGM_KokiriForest").iter().filter(|c| c.key == "BGM_Kokiri_Daytime_01").map(|c| link.asset(&raw, c).unwrap()).collect();
            println!("{text}: Kokiri Forest day plays {kokiri:?}");
            outs.push(raw);
            let _ = fs::remove_dir_all(&out);
        }
        assert_ne!(outs[0], outs[1]);
    }

    #[test]
    fn every_real_track_can_move_except_the_listed_ones() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let old: Byml = rf.read_byml(BGM_FILE).unwrap();
        let vanilla: Vec<u8> = rf.read_zs(SLINK).unwrap();
        let link: Link = Link::read(&vanilla).unwrap();
        let top: PB = root.join(STREAM);
        let have = |k: &str| top.join(format!("{k}.bwav")).is_file();
        let sorts: Sorts = sorts_of(&mut rf, &top);
        let Some(Node::Map(all)) = old.root.get("BGM") else {
            panic!();
        };
        let duck: BS<String> = crate::fanfare::ducking_groups(&rf.read_byml(silence::GROUP_FILE).unwrap());
        assert_eq!(duck, BS::from(["FanfareDefault".to_string()]));
        let fanfares: BS<String> = link.calls.iter().filter(|c| link.group(&vanilla, c).is_some_and(|g| duck.contains(&g))).filter_map(|c| link.asset(&vanilla, c)).collect();
        assert_eq!(fanfares.len(), 12, "{fanfares:?}");
        let mut calls: BM<(u32, String), (String, BS<String>)> = BM::new();
        for (name, e) in all {
            if kind(name, sorts.of(user(name, e))).is_none() {
                continue;
            }
            let user: &str = e.get("SLinkUserName").and_then(|u| u.as_str()).unwrap();
            for node in e.get("Node").and_then(|n| n.as_arr()).unwrap_or(&[]) {
                let Some(k) = node.get("Key").and_then(|k| k.as_str()).filter(|k| have(k) && (!side(k) || collapse::of(name).is_some())) else {
                    continue;
                };
                let at: (u32, String) = (crate::rsizetable::hash(user), k.to_string());
                calls.entry(at).or_insert_with(|| (user.to_string(), BS::new())).1.insert(name.clone());
            }
        }
        calls.retain(|at, (_, events)| events.iter().any(|e| collapse::of(e).is_none_or(|(a, _)| a.key == at.1)));
        let ranch: u32 = crate::rsizetable::hash("BGM_LonLonRanch");
        for m in [Music::Grouped, Music::Anywhere] {
            let mut moved: BS<(u32, String)> = BS::new();
            let mut fanfare_moves: usize = 0;
            for i in 0..60 {
                let mut y: Byml = old.clone();
                shuffle_music(&mut y, m, &format!("move {i}"), &have, &|k| file_loops(&top.join(format!("{k}.bwav"))), &|u| sorts.of(u));
                let mut raw: Vec<u8> = vanilla.clone();
                link.retarget(&mut raw, &moves(&old, &y)).unwrap();
                for c in &link.calls {
                    let (Some(was), Some(now)) = (link.asset(&vanilla, c), link.asset(&raw, c)) else {
                        continue;
                    };
                    if was != now {
                        assert_eq!(fanfares.contains(&was), fanfares.contains(&now), "{} seed {i}: {was} -> {now}", m.id());
                        assert!(!fanfares.contains(&now) || !file_loops(&top.join(format!("{now}.bwav"))), "{now}");
                        fanfare_moves += usize::from(fanfares.contains(&was));
                    }
                }
                let heard: BS<String> = link.calls.iter().filter(|c| c.user == ranch && calls.contains_key(&(c.user, c.key.clone()))).map(|c| {
                    let now: String = link.asset(&raw, c).unwrap();
                    if now == c.key { "its own".to_string() } else { now }
                }).collect();
                assert_eq!(heard.len(), 1, "{} seed {i}: {heard:?}", m.id());
                assert!(!heard.contains("its own"), "{} seed {i}", m.id());
                for c in &link.calls {
                    if link.asset(&raw, c) != link.asset(&vanilla, c) {
                        moved.insert((c.user, c.key.clone()));
                    }
                }
            }
            let stuck: Vec<String> = calls.iter().filter(|(at, _)| !moved.contains(*at)).map(|(at, (user, events))| format!("{user}/{} {:?}", at.1, events)).collect();
            println!("{}: {} of {} calls never move; fanfare calls moved {fanfare_moves} times over 60 seeds, always to a fanfare", m.id(), stuck.len(), calls.len());
            let still: Vec<&String> = fanfares.iter().filter(|f| !moved.iter().any(|(u, k)| *u == crate::rsizetable::hash(f) && k == *f)).collect();
            println!("{}: fanfares that never move: {still:?}", m.id());
            assert_eq!(still, vec!["BGM_ItemGet_Intro"], "{}", m.id());
            for s in &stuck {
                println!("STUCK {} {s}", m.id());
            }
            assert!(stuck.is_empty(), "{} {stuck:?}", m.id());
        }
    }

    #[test]
    fn events_that_share_a_sound_user_move_its_calls_and_the_owner_wins() {
        let aliased = |name: &str, user: &str, key: &str| -> (String, Node) {
            let (n, mut e): (String, Node) = ev(name, key);
            if let Node::Map(m) = &mut e {
                m.push(("SLinkUserName".to_string(), Node::Str(user.to_string())));
            }
            (n, e)
        };
        let table_of = |keys: [&str; 4]| -> Byml {
            let all: Vec<(String, Node)> = vec![aliased("BGM_Ranch_Child", "BGM_Ranch", keys[0]), aliased("BGM_Ranch_Adult", "BGM_Ranch", keys[1]), aliased("BGM_Pond", "BGM_Town", keys[2]), aliased("BGM_Town", "BGM_Town", keys[3])];
            Byml { root: Node::Map(vec![("BGM".to_string(), Node::Map(all))]), version: 7, big: false }
        };
        let want: BM<(String, String), String> = moves(&table_of(["day", "night", "town", "town"]), &table_of(["x", "y", "pond", "town"]));
        let expect: BM<(String, String), String> = [("day", "x"), ("night", "y")].iter().map(|(k, n)| (("BGM_Ranch".to_string(), k.to_string()), n.to_string())).collect();
        assert_eq!(want, expect);
    }

    #[test]
    fn events_with_a_user_and_no_owner_trade_as_one_track() {
        let aliased = |name: &str, nodes: (String, Node)| -> (String, Node) {
            let mut e: Node = nodes.1;
            if let Node::Map(m) = &mut e {
                m.push(("SLinkUserName".to_string(), Node::Str("BGM_Ranch".to_string())));
            }
            (name.to_string(), e)
        };
        let all: Vec<(String, Node)> = vec![aliased("BGM_Ranch_Adult", ev("a", "adult_1")), aliased("BGM_Ranch_Child", layered_ev("c", &["child_1", "child_2"]))];
        let y: Byml = Byml { root: Node::Map(vec![("BGM".to_string(), Node::Map(all))]), version: 7, big: false };
        let ev: Vec<Event> = events(&y, &|_| true, &|_| true, &fan);
        assert_eq!(ev.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), vec!["adult_1", "adult_1"]);
        assert!(layered(&y, &|_| true, &fan).is_empty());
    }

    fn layered_ev(name: &str, keys: &[&str]) -> (String, Node) {
        let mut nodes: Vec<Node> = vec![Node::Map(vec![("Type".to_string(), Node::Str("Fork".to_string()))])];
        for k in keys {
            nodes.push(Node::Map(vec![("Key".to_string(), Node::Str(k.to_string())), ("Type".to_string(), Node::Str("Asset".to_string()))]));
        }
        (name.to_string(), Node::Map(vec![("Node".to_string(), Node::Arr(nodes))]))
    }

    #[test]
    fn layered_themes_trade_whole_stem_sets() {
        let fresh = || {
            let all: Vec<(String, Node)> = vec![layered_ev("BGM_A", &["a1", "a2", "a3"]), layered_ev("BGM_B", &["b1", "b2"])];
            Byml { root: Node::Map(vec![("BGM".to_string(), Node::Map(all))]), version: 7, big: false }
        };
        let moved = (0..40).find_map(|i| {
            let mut y: Byml = fresh();
            (shuffle_music(&mut y, Music::Grouped, &format!("s{i}"), &|_| true, &|_| true, &fan) > 0).then_some(y)
        });
        let y: Byml = moved.unwrap();
        let a: Vec<String> = stems(y.root.get("BGM").unwrap().get("BGM_A").unwrap(), &|_| true).unwrap();
        assert!(a.iter().all(|k| k.starts_with('b')));
    }

    #[test]
    fn a_track_that_plays_once_is_given_a_new_one_and_never_given_away() {
        let rows: [(&str, &str); 4] = [("BGM_ForestTemple", "loop_a"), ("BGM_ShadowTemple", "loop_b"), ("BGM_WaterTemple", "once"), ("BGM_GoronCity", "loop_c")];
        for s in 0..40 {
            let mut y: Byml = table(&rows);
            shuffle_music(&mut y, Music::Grouped, &format!("s{s}"), &|_| true, &|k| k != "once", &fan);
            let k: BM<String, String> = keys(&y);
            for (name, own) in rows {
                assert!(k[name] != own && k[name] != "once", "s{s} {name} {}", k[name]);
            }
        }
    }

    struct Built {
        old: Byml,
        new: Byml,
        vanilla: Vec<u8>,
        link: Vec<u8>,
        sizes: (u64, u64, u32, u32),
        note: String,
    }

    fn built(root: &P, m: Music, seed: &str) -> Built {
        let mut rf: Romfs = Romfs::open(root).unwrap();
        let out: PB = std::env::temp_dir().join(format!("ootrr_areas_{}_{}_{seed}", std::process::id(), m.id()));
        let _ = fs::remove_dir_all(&out);
        let c: Cosmetics = Cosmetics { music: m, seed: seed.to_string(), ..Cosmetics::default() };
        let note: String = apply(&out, root, &c).unwrap().remove(0);
        let mut read = |rel: &str| -> Vec<u8> { rf.zs.decompress(&fs::read(out.join("romfs").join(rel)).unwrap()).unwrap() };
        let table: Vec<u8> = read(BGM_FILE);
        let link: Vec<u8> = read(SLINK);
        let ours: Rst = Rst::parse(&read(rsizetable::TABLE_PATH)).unwrap();
        let game: Rst = rsizetable::load(&mut rf).unwrap();
        let was: Vec<u8> = rf.read_zs(BGM_FILE).unwrap();
        let sizes: (u64, u64, u32, u32) = (was.len() as u64, table.len() as u64, game.get(BGM_FILE).unwrap(), ours.get(BGM_FILE).unwrap());
        let _ = fs::remove_dir_all(&out);
        Built { old: Byml::parse(&was).unwrap(), new: Byml::parse(&table).unwrap(), vanilla: rf.read_zs(SLINK).unwrap(), link, sizes, note }
    }

    fn nodes<'a>(y: &'a Byml, event: &str) -> &'a [Node] {
        y.root.get("BGM").unwrap().get(event).unwrap().get("Node").unwrap().as_arr().unwrap()
    }

    fn of_type<'a>(all: &'a [Node], t: &str) -> Vec<&'a Node> {
        all.iter().filter(|n| n.get("Type").and_then(|x| x.as_str()) == Some(t)).collect()
    }

    fn conditions(n: &Node) -> Vec<Option<&Node>> {
        n.get("Transition").unwrap().as_arr().unwrap().iter().map(|t| t.get("ConditionBin")).collect()
    }

    #[test]
    fn every_moved_area_theme_is_one_looping_track_that_nothing_restarts() {
        let Some(root) = real() else {
            return;
        };
        let top: PB = root.join(STREAM);
        let loops = |k: &str| file_loops(&top.join(format!("{k}.bwav")));
        for (m, seed) in [(Music::Anywhere, "listen-1"), (Music::Anywhere, "two"), (Music::Grouped, "three"), (Music::Grouped, "four")] {
            let b: Built = built(&root, m, seed);
            let link: Link = Link::read(&b.link).unwrap();
            let mut done: usize = 0;
            let (mut timed, mut parted): (usize, usize) = (0, 0);
            for (a, _) in collapse::areas() {
                for &event in a.events {
                    let was: &[Node] = nodes(&b.old, event);
                    let now: &[Node] = nodes(&b.new, event);
                    timed += usize::from(was.iter().any(|n| n.get("IsDurationAuto") == Some(&Node::Bool(false))));
                    parted += usize::from(of_type(was, "Asset").len() > 1);
                    let assets: Vec<&Node> = of_type(now, "Asset");
                    assert_eq!(assets.len(), 1, "{event}");
                    assert_eq!(assets[0].get("Key").unwrap().as_str(), Some(a.key), "{event}");
                    assert_eq!(assets[0].get("IsDurationAuto"), Some(&Node::Bool(true)), "{event}");
                    assert!(now.iter().all(|n| n.get("Duration").is_none()), "{event}");
                    assert_eq!(now.len(), if a.quiet_at_night { 4 } else { 2 }, "{event}");
                    let entry: &Node = b.new.root.get("BGM").unwrap().get(event).unwrap();
                    assert_eq!(entry.get("TransitionParam"), Some(&Node::Arr(Vec::new())), "{event}");
                    assert_eq!(conditions(of_type(was, "Start")[0]), conditions(of_type(now, "Start")[0]), "{event}");
                    let to: &Node = of_type(now, "Start")[0].get("Transition").unwrap().as_arr().unwrap()[0].get("DestinationNode").unwrap();
                    if a.quiet_at_night {
                        let (switch, wait): (&Node, &Node) = (of_type(now, "Switch")[0], of_type(now, "Wait")[0]);
                        assert_eq!(Some(to), switch.get("Name"), "{event}");
                        assert_eq!(wait.get("IsInfinity"), Some(&Node::Bool(true)), "{event}");
                        assert_eq!(conditions(assets[0]).len(), 1, "{event}");
                        assert_eq!(conditions(assets[0])[0], conditions(switch)[0], "{event}");
                        assert_ne!(conditions(wait)[0], conditions(switch)[0], "{event}");
                    } else {
                        assert_eq!(Some(to), assets[0].get("Name"), "{event}");
                        assert!(conditions(assets[0]).is_empty(), "{event}");
                    }
                    let names: BS<&str> = now.iter().filter_map(|n| n.get("Name").and_then(|x| x.as_str())).collect();
                    assert_eq!(names.len(), now.len(), "{event}");
                    let user: &str = entry.get("SLinkUserName").unwrap().as_str().unwrap();
                    let calls: Vec<_> = link.calls_of(user).into_iter().filter(|c| c.key == a.key).collect();
                    assert!(!calls.is_empty(), "{event}: no sound link call for {}", a.key);
                    for c in calls {
                        let heard: String = link.asset(&b.link, c).unwrap();
                        assert!(heard != a.key && loops(&heard), "{seed} {event}: {heard}");
                    }
                    done += 1;
                }
            }
            let (Some(Node::Map(was)), Some(Node::Map(now))) = (b.old.root.get("BGM"), b.new.root.get("BGM")) else {
                panic!();
            };
            assert_eq!(was.len(), now.len());
            for (x, y) in was.iter().zip(now) {
                assert_eq!(x.0, y.0);
                assert!(collapse::of(&x.0).is_some() || x.1 == y.1, "{} changed", x.0);
            }
            let (old_len, new_len, game, ours): (u64, u64, u32, u32) = b.sizes;
            assert!(u64::from(ours) >= u64::from(game) + new_len.saturating_sub(old_len));
            assert!(b.note.contains(&format!("{done} area themes")), "{}", b.note);
            println!("{} {seed}: {done} events rewritten ({parted} had several parts, {timed} had fixed lengths), table {old_len} -> {new_len} bytes", m.id());
            assert_eq!(done, collapse::areas().map(|a| a.0.events.len()).sum::<usize>(), "{seed}");
            assert!(collapse::of("BGM_DungeonBoss_Volvagia").is_none());
            assert!(timed >= 15 && parted >= 20, "{timed} {parted}");
        }
    }

    #[test]
    fn every_track_handed_out_loops_and_ganon_and_the_escape_keep_their_own() {
        let Some(root) = real() else {
            return;
        };
        let top: PB = root.join(STREAM);
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sorts: Sorts = sorts_of(&mut rf, &top);
        let duck: BS<String> = crate::fanfare::ducking_groups(&rf.read_byml(silence::GROUP_FILE).unwrap());
        let own: [&str; 3] = ["BGM_ItemGet_FromZelda", "BGM_SleepInBed", "BGM_SleepInBedToEnemyMuseum"];
        for u in own {
            assert_eq!(sorts.of(u), Sort::Kept, "{u}");
        }
        for (m, seed) in [(Music::Anywhere, "listen-1"), (Music::Anywhere, "five"), (Music::Grouped, "six")] {
            let b: Built = built(&root, m, seed);
            let before: Link = Link::read(&b.vanilla).unwrap();
            let after: Link = Link::read(&b.link).unwrap();
            let kept: BS<u32> = UNSHUFFLED.iter().chain(own.iter()).map(|u| crate::rsizetable::hash(u)).collect();
            let mut handed: usize = 0;
            for (c, d) in after.calls.iter().zip(before.calls.iter()) {
                let (now, was): (String, String) = (after.asset(&b.link, c).unwrap_or_default(), before.asset(&b.vanilla, d).unwrap_or_default());
                assert!(!kept.contains(&c.user) || now == was, "{seed} {was} -> {now}");
                let fanfare: bool = before.group(&b.vanilla, d).is_some_and(|g| duck.contains(&g));
                if now != was && !fanfare {
                    assert!(!UNSHUFFLED.iter().any(|u| now.starts_with(u) && !now.starts_with("BGM_DungeonBoss_Ganondorf")), "{seed} {was} -> {now}");
                    assert!(file_loops(&top.join(format!("{now}.bwav"))), "{seed} {was} -> {now}");
                    handed += 1;
                }
            }
            assert!(handed >= 40, "{handed}");
        }
    }

    #[test]
    fn writing_the_music_table_back_unchanged_keeps_every_value() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(BGM_FILE).unwrap();
        let old: Byml = Byml::parse(&raw).unwrap();
        let new: Vec<u8> = old.write().unwrap();
        println!("music table written back: {} -> {} bytes, byte-identical {}", raw.len(), new.len(), raw == new);
        assert_eq!(Byml::parse(&new).unwrap(), old);
    }

    #[test]
    fn pack_songs_are_dealt_first_and_every_place_takes_one_while_they_last() {
        let from: BS<String> = (0..10).map(|i| format!("k{i}")).collect();
        let two: BS<String> = ["s1".to_string(), "s2".to_string()].into_iter().collect();
        let give: BS<String> = from.iter().chain(&two).cloned().collect();
        let d: BM<String, String> = deal(&from, &give, &two, &mut Rng::from_text("x"));
        let got: BS<&String> = d.values().collect();
        assert!(two.iter().all(|s| got.contains(s)), "{d:?}");
        let many: BS<String> = (0..20).map(|i| format!("s{i}")).collect();
        let give: BS<String> = from.iter().chain(&many).cloned().collect();
        let d: BM<String, String> = deal(&from, &give, &many, &mut Rng::from_text("x"));
        assert!(d.values().all(|v| many.contains(v)));
        assert_eq!(d.values().collect::<BS<_>>().len(), 10);
    }

    #[test]
    fn custom_music_needs_music() {
        let c: Cosmetics = Cosmetics { music: Music::Silent, custom_music: Some(PB::from("songs")), ..Cosmetics::default() };
        assert!(apply(P::new("unused"), P::new("unused"), &c).is_err());
    }

    #[test]
    fn picks_win_over_the_deal_and_move_alone_with_the_shuffle_off() {
        let ev: Vec<Event> = music_places::SPOTS.iter().map(|s| (s.key.to_string(), s.key.to_string(), if s.kind == "fanfare" { Kind::Fanfare } else { Kind::Theme }, s.gives)).collect();
        let songs: BS<String> = ["BGM_OOTRR_Tune".to_string()].into_iter().collect();
        let mut picks: BM<String, String> = BM::new();
        picks.insert("BGM_GoronCity".into(), "BGM_OOTRR_Tune".into());
        picks.insert("BGM_SEQ_FIELDRA0".into(), "BGM_GoronCity".into());
        picks.insert("BGM_ItemGet_Small".into(), "BGM_OOTRR_Tune".into());
        let off: BM<String, (String, String)> = plan(&ev, Music::Off, &mut Rng::from_text("a"), &songs, &picks, &BS::new(), &music_places::fanfare_seconds);
        let moved: BM<&str, &str> = off.iter().filter(|(k, v)| **k != v.1).map(|(k, v)| (k.as_str(), v.1.as_str())).collect();
        assert_eq!(moved, [("BGM_GoronCity", "BGM_OOTRR_Tune"), ("BGM_SEQ_FIELDRA0", "BGM_GoronCity")].into_iter().collect(), "a song is no fanfare");
        let on: BM<String, (String, String)> = plan(&ev, Music::Anywhere, &mut Rng::from_text("a"), &songs, &picks, &BS::new(), &music_places::fanfare_seconds);
        assert_eq!(on["BGM_GoronCity"].1, "BGM_OOTRR_Tune");
        assert_eq!(on["BGM_SEQ_FIELDRA0"].1, "BGM_GoronCity");
    }

    #[test]
    fn blocked_tracks_are_never_dealt_but_a_pick_still_plays() {
        let songs: BS<String> = ["BGM_OOTRR_Keep".to_string(), "BGM_OOTRR_Gone".to_string()].into_iter().collect();
        let blocked: BS<String> = ["BGM_OOTRR_Gone".to_string(), "BGM_GoronCity".to_string(), "BGM_ZoraDomain".to_string()].into_iter().collect();
        for m in [Music::Grouped, Music::Anywhere] {
            for seed in ["a", "b", "c", "d"] {
                let r: BM<String, String> = roll_music(m, seed, &songs, &blocked);
                for (place, track) in &r {
                    assert!(place == track || !blocked.contains(track), "{place} got the blocked {track}");
                }
                assert!(r.values().any(|t| t == "BGM_OOTRR_Keep"), "the open song still leads the deal");
            }
        }
        let ev: Vec<Event> = music_places::SPOTS.iter().map(|s| (s.key.to_string(), s.key.to_string(), if s.kind == "fanfare" { Kind::Fanfare } else { Kind::Theme }, s.gives)).collect();
        let picks: BM<String, String> = [("BGM_House".to_string(), "BGM_GoronCity".to_string())].into_iter().collect();
        let to: BM<String, (String, String)> = plan(&ev, Music::Grouped, &mut Rng::from_text("a"), &songs, &picks, &blocked, &music_places::fanfare_seconds);
        assert_eq!(to["BGM_House"].1, "BGM_GoronCity");
        let all: BS<String> = giving().into_iter().chain(songs.iter().cloned()).collect();
        let r: BM<String, String> = roll_music(Music::Grouped, "a", &songs, &all);
        assert!(r.iter().any(|(p, t)| p != t), "with every track blocked, the shuffle still deals rather than leaving all in place");
    }

    #[test]
    fn every_pick_plays_whatever_the_shuffle_deals() {
        let Some(root) = real() else {
            return;
        };
        let base: PB = std::env::temp_dir().join(format!("ootrr_picks_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let music: PB = base.join("songs");
        fs::create_dir_all(&music).unwrap();
        let mut picks: BM<String, String> = BM::new();
        for (i, s) in music_places::SPOTS.iter().enumerate() {
            let ff: bool = s.kind == "fanfare";
            let stem: String = if ff { format!("Tune{i}_fanfare") } else { format!("Tune{i}") };
            wav(&music.join(format!("{stem}.wav")), 200.0 + i as f64 * 7.0, 0.6);
            let name: String = if ff { format!("BGM_OOTRR_FF_Tune{i}") } else { format!("BGM_OOTRR_Tune{i}") };
            picks.insert(s.key.to_string(), name);
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let old: Byml = rf.read_byml(BGM_FILE).unwrap();
        let names: BM<u32, String> = match old.root.get("BGM") {
            Some(Node::Map(m)) => m.iter().flat_map(|(n, e)| [n.clone(), user(n, e).to_string()]).map(|n| (crate::rsizetable::hash(&n), n)).collect(),
            _ => BM::new(),
        };
        let ours: BS<String> = places_of(&root).unwrap().into_iter().flat_map(|p| p.events).filter_map(|e| old.root.get("BGM").and_then(|b| b.get(&e)).map(|n| user(&e, n).to_string())).collect();
        let vanilla: Vec<u8> = rf.read_zs(SLINK).unwrap();
        let vlink: Link = Link::read(&vanilla).unwrap();
        for m in [Music::Off, Music::Grouped, Music::Anywhere] {
            let out: PB = base.join(m.id());
            let c: Cosmetics = Cosmetics { music: m, seed: "probe".to_string(), custom_music: Some(music.clone()), music_picks: picks.clone(), ..Cosmetics::default() };
            let notes: Vec<String> = apply(&out, &root, &c).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&fs::read(out.join("romfs").join(SLINK)).unwrap()).unwrap();
            let link: Link = Link::read(&raw).unwrap();
            let mut bad: Vec<String> = Vec::new();
            let mut good: usize = 0;
            for (c, d) in link.calls.iter().zip(vlink.calls.iter()) {
                let Some(was) = vlink.asset(&vanilla, d) else {
                    continue;
                };
                let Some(want) = picks.get(&was) else {
                    continue;
                };
                let who: String = names.get(&c.user).cloned().unwrap_or_else(|| format!("{:08x}", c.user));
                if !ours.contains(&who) {
                    continue;
                }
                let now: String = link.asset(&raw, c).unwrap_or_default();
                if &now == want {
                    good += 1;
                } else {
                    bad.push(format!("{who} key {} was {was} now {now} want {want}", c.key));
                }
            }
            assert!(bad.is_empty(), "{}: {bad:#?}", m.id());
            assert!(good >= 60, "{}: {good}", m.id());
            assert!(!notes.iter().any(|n| n.contains("skipped") || n.contains("Music picks")), "{notes:?}");
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn short_fanfare_places_are_never_dealt_long_fanfares() {
        let ev: Vec<Event> = music_places::SPOTS.iter().map(|s| (s.key.to_string(), s.key.to_string(), if s.kind == "fanfare" { Kind::Fanfare } else { Kind::Theme }, s.gives)).collect();
        let songs: BS<String> = ["BGM_OOTRR_FF_Long".to_string(), "BGM_OOTRR_FF_Short".to_string()].into_iter().collect();
        let secs = |k: &str| match k {
            "BGM_OOTRR_FF_Long" => Some(7.5),
            "BGM_OOTRR_FF_Short" => Some(1.5),
            _ => music_places::fanfare_seconds(k),
        };
        let mut moved: usize = 0;
        for m in [Music::Grouped, Music::Anywhere] {
            for seed in 0..40 {
                let to: BM<String, (String, String)> = plan(&ev, m, &mut Rng::from_text(&format!("f{seed}")), &songs, &BM::new(), &BS::new(), &secs);
                for (place, (_, track)) in to.iter().filter(|(p, _)| music_places::spot(p).is_some_and(|s| s.kind == "fanfare")) {
                    assert!(music_places::fanfare_fits(place, secs(track)), "{} seed {seed}: {place} got {track}", m.id());
                    moved += 1;
                }
                let got: BS<&String> = to.values().map(|v| &v.1).collect();
                assert!(songs.iter().all(|s| got.contains(s)), "both songs still find a place: {to:?}");
            }
        }
        assert!(moved > 300, "{moved}");
    }

    fn giving() -> Vec<String> {
        music_places::SPOTS.iter().filter(|s| s.gives).map(|s| s.key.to_string()).collect()
    }

    #[test]
    fn fanfare_songs_go_to_fanfare_places_and_songs_to_the_rest() {
        let ev: Vec<Event> = music_places::SPOTS.iter().map(|s| (s.key.to_string(), s.key.to_string(), if s.kind == "fanfare" { Kind::Fanfare } else { Kind::Theme }, s.gives)).collect();
        let songs: BS<String> = ["BGM_OOTRR_FF_Win".to_string(), "BGM_OOTRR_Town".to_string()].into_iter().collect();
        for m in [Music::Grouped, Music::Anywhere] {
            let to: BM<String, (String, String)> = plan(&ev, m, &mut Rng::from_text("f"), &songs, &BM::new(), &BS::new(), &music_places::fanfare_seconds);
            let at = |song: &str| to.iter().filter(|(_, v)| v.1 == song).map(|(k, _)| music_places::spot(k).unwrap().kind).collect::<Vec<_>>();
            assert!(!at("BGM_OOTRR_FF_Win").is_empty() && at("BGM_OOTRR_FF_Win").iter().all(|k| *k == "fanfare"), "{m:?}");
            assert!(!at("BGM_OOTRR_Town").is_empty() && at("BGM_OOTRR_Town").iter().all(|k| *k != "fanfare"), "{m:?}");
        }
        assert!(music_places::fits("BGM_ItemGet_Small", "BGM_OOTRR_FF_Win", &songs));
        assert!(!music_places::fits("BGM_GoronCity", "BGM_OOTRR_FF_Win", &songs));
    }

    #[test]
    fn editor_rolls_give_every_place_a_track_that_fits() {
        let songs: BS<String> = ["BGM_OOTRR_A".to_string(), "BGM_OOTRR_B".to_string()].into_iter().collect();
        for m in [Music::Grouped, Music::Anywhere] {
            let a: BM<String, String> = roll_music(m, "one", &songs, &BS::new());
            assert_eq!(a, roll_music(m, "one", &songs, &BS::new()));
            assert_ne!(a, roll_music(m, "two", &songs, &BS::new()));
            assert_eq!(a.len(), music_places::SPOTS.len());
            assert!(a.iter().all(|(p, t)| music_places::fits(p, t, &songs)), "{a:?}");
            assert!(songs.iter().all(|s| a.values().any(|t| t == s)), "songs are dealt first");
        }
    }

    fn wav(at: &P, hz: f64, secs: f64) {
        let n: usize = (44100.0 * secs) as usize;
        let data: Vec<u8> = (0..n).flat_map(|i| (((i as f64 * hz * 2.0 * std::f64::consts::PI / 44100.0).sin() * 12000.0) as i16).to_le_bytes()).collect();
        let mut w: Vec<u8> = b"RIFF".to_vec();
        w.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        for v in [16u32] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        for v in [1u16, 1] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        for v in [44100u32, 88200] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        for v in [2u16, 16] {
            w.extend_from_slice(&v.to_le_bytes());
        }
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(&data);
        fs::write(at, w).unwrap();
    }

    #[test]
    fn custom_songs_play_by_name_and_the_seed_holds_links_to_the_songs_it_plays() {
        let Some(root) = real() else {
            return;
        };
        let base: PB = std::env::temp_dir().join(format!("ootrr_custom_music_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let music: PB = base.join("songs");
        fs::create_dir_all(&music).unwrap();
        wav(&music.join("Song One.wav"), 440.0, 3.0);
        wav(&music.join("song-two.WAV"), 330.0, 2.0);
        fs::write(music.join("readme.txt"), "not a song").unwrap();
        let names: BS<String> = ["BGM_OOTRR_Song_One".to_string(), "BGM_OOTRR_song_two".to_string()].into_iter().collect();
        let c: Cosmetics = Cosmetics { music: Music::Grouped, seed: "pack".to_string(), custom_music: Some(music.clone()), ..Cosmetics::default() };
        let out: PB = base.join("mod");
        let notes: Vec<String> = apply(&out, &root, &c).unwrap();
        assert!(notes.iter().any(|n| n.contains("encoded 2 new")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("2 of your 2 songs")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("carries the 2 songs it plays: 2 linked")), "{notes:?}");
        let pack: PB = music.join(music_pack::CACHE);
        let seed_songs: PB = out.join("romfs").join(STREAM);
        for n in &names {
            let cached: Vec<u8> = fs::read(pack.join(format!("{n}.bwav"))).unwrap();
            assert!(fs::read(seed_songs.join(format!("{n}.bwav"))).unwrap() == cached, "{n}");
        }
        assert_eq!(fs::read_dir(&seed_songs).unwrap().count(), 2, "only the songs played");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let read = |rf: &mut Romfs, rel: &str| -> Vec<u8> { rf.zs.decompress(&fs::read(out.join("romfs").join(rel)).unwrap()).unwrap() };
        let raw: Vec<u8> = read(&mut rf, SLINK);
        assert_eq!(u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize, raw.len());
        let link: Link = Link::read(&raw).unwrap();
        let heard: BS<String> = link.calls.iter().filter_map(|c| link.asset(&raw, c)).filter(|a| a.starts_with(music_pack::PREFIX)).collect();
        assert_eq!(heard, names);
        let bank: Vec<u8> = read(&mut rf, music_pack::bank::BARS);
        let at: BM<u32, usize> = sfx::entries(&bank).unwrap().into_iter().collect();
        for n in &names {
            let copy: Vec<u8> = music_pack::bwav::twin(&fs::read(pack.join(format!("{n}.bwav"))).unwrap());
            let w: usize = at[&crate::rsizetable::hash(n)];
            assert!(bank[w..w + copy.len()] == copy[..], "{n}");
        }
        let t: Rst = Rst::parse(&read(&mut rf, rsizetable::TABLE_PATH)).unwrap();
        let game: Rst = rsizetable::load(&mut rf).unwrap();
        assert!(t.get(SLINK).unwrap() > game.get(SLINK).unwrap());
        assert!(t.get(music_pack::bank::BARS).unwrap() > game.get(music_pack::bank::BARS).unwrap());
        let again: PB = base.join("again");
        let notes: Vec<String> = apply(&again, &root, &c).unwrap();
        assert!(!notes.iter().any(|n| n.contains("encoded")), "the pack is reused: {notes:?}");
        assert!(fs::read(again.join("romfs").join(SLINK)).unwrap() == fs::read(out.join("romfs").join(SLINK)).unwrap());
        fs::remove_file(music.join("song-two.WAV")).unwrap();
        let (mut p, _): (music_pack::Pack, Vec<String>) = music_pack::scan(&music, &pack, None, &mut rf).unwrap();
        music_pack::make(&mut p, &BS::new(), &mut rf).unwrap();
        assert!(!pack.join("BGM_OOTRR_song_two.bwav").exists());
        assert!(out.join("romfs").join(STREAM).join("BGM_OOTRR_song_two.bwav").is_file(), "a built seed keeps its songs");
        assert_eq!(p.songs.len(), 1);
        let cr: PB = base.join("cache root");
        assert_eq!(music_pack::cache_dir(&cr, &music), music_pack::cache_dir(&cr, &PB::from(format!("{}/", music.to_string_lossy().to_uppercase()))));
        assert_ne!(music_pack::cache_dir(&cr, &music), music_pack::cache_dir(&cr, &base));
        let mut picks: BM<String, String> = BM::new();
        picks.insert("BGM_GoronCity".into(), "BGM_OOTRR_Song_One".into());
        picks.insert("BGM_SEQ_FIELDRA0".into(), "BGM_GoronCity".into());
        picks.insert("BGM_Kokiri_Daytime_01".into(), "BGM_Kokiri_Daytime_01".into());
        let off: Cosmetics = Cosmetics { music: Music::Off, seed: "pack".to_string(), custom_music: Some(music.clone()), music_picks: picks, ..Cosmetics::default() };
        let hand: PB = base.join("hand");
        let notes: Vec<String> = apply(&hand, &root, &off).unwrap();
        assert!(notes[0].contains("2 places play the tracks picked"), "{notes:?}");
        assert_eq!(fs::read_dir(hand.join("romfs").join(STREAM)).unwrap().count(), 1, "only the picked song");
        let raw: Vec<u8> = rf.zs.decompress(&fs::read(hand.join("romfs").join(SLINK)).unwrap()).unwrap();
        let link: Link = Link::read(&raw).unwrap();
        let heard: BS<String> = link.calls.iter().filter_map(|c| link.asset(&raw, c)).filter(|a| a.starts_with(music_pack::PREFIX)).collect();
        assert_eq!(heard, ["BGM_OOTRR_Song_One".to_string()].into_iter().collect());
        let game: Vec<u8> = rf.zs.decompress(&rf.read(SLINK).unwrap()).unwrap();
        let count = |raw: &[u8], l: &Link, k: &str| l.calls.iter().filter(|c| l.asset(raw, c).as_deref() == Some(k)).count();
        let glink: Link = Link::read(&game).unwrap();
        assert_eq!(count(&raw, &link, "BGM_SEQ_FIELDRA0"), 0, "the field plays Goron City");
        assert_eq!(count(&raw, &link, "BGM_GoronCity"), count(&game, &glink, "BGM_SEQ_FIELDRA0"));
        assert_eq!(count(&raw, &link, "BGM_OOTRR_Song_One"), count(&game, &glink, "BGM_GoronCity"));
        assert_eq!(count(&raw, &link, "BGM_Kokiri_Daytime_01"), count(&game, &glink, "BGM_Kokiri_Daytime_01"), "an Original pick changes nothing");
        let _ = fs::remove_dir_all(&base);
    }
}
