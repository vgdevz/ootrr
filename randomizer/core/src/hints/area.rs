//! The hint area of a location. Every hint (a stone's item, Way of the Hero and foolish lines, the
//! characters' hints) names a place through here, so one place has one name.
//!
//! A location's area is asked from what knows it, in this order: the menu scrubs' own table, the
//! catalog (where the game's map files put it), its name, and last the logic world (the region
//! the location is in), which knows the ones named after no place: "Song from Impa", "Sheik in
//! Forest", the Gerudo's card. Each of those spells places its own way ("Gerudo's Fortress",
//! "GERUDO_FORTRESS", "GF "), which once made two areas out of one: a stone called "the Gerudo
//! Fortress" foolish for its cow and archery prizes while the chest on its roof, filed under
//! "Gerudo's Fortress", held a Hookshot. So every answer goes through `canon`, and a spelling it
//! does not know is no area at all.

use std::collections::BTreeMap as BM;
use std::sync::OnceLock;

use crate::slice::data::Data;
use crate::world::{RegionId, World};

/// The name a hint says, and the other spellings of the place (compared without case, spaces,
/// punctuation or a leading "the").
pub const AREAS: [(&str, &[&str]); 34] = [
    ("Kokiri Forest", &[]),
    ("the Lost Woods", &[]),
    ("the Sacred Forest Meadow", &[]),
    ("Hyrule Field", &[]),
    ("Lake Hylia", &[]),
    ("Gerudo Valley", &[]),
    // The hideout is the inside of the fortress: its jails, kitchen and corridors.
    ("the Gerudo Fortress", &["Gerudo's Fortress", "Thieves' Hideout"]),
    ("the Haunted Wasteland", &[]),
    ("the Desert Colossus", &[]),
    ("the Market", &[]),
    ("the Temple of Time", &[]),
    ("Hyrule Castle", &["Castle Grounds"]),
    ("the area outside Ganon's Castle", &["Outside Ganon's Castle"]),
    ("Kakariko Village", &[]),
    ("the Graveyard", &[]),
    ("Death Mountain Trail", &["Death Mountain"]),
    ("Death Mountain Crater", &[]),
    ("Goron City", &[]),
    ("Zora's River", &["Zora River"]),
    ("Zora's Domain", &[]),
    ("Zora's Fountain", &[]),
    ("Lon Lon Ranch", &[]),
    ("the Deku Tree", &[]),
    ("Dodongo's Cavern", &[]),
    ("Jabu Jabu's Belly", &[]),
    ("the Forest Temple", &[]),
    ("the Fire Temple", &[]),
    ("the Water Temple", &[]),
    ("the Shadow Temple", &[]),
    ("the Spirit Temple", &[]),
    ("the Bottom of the Well", &[]),
    ("the Ice Cavern", &[]),
    ("the Gerudo Training Ground", &[]),
    ("Ganon's Castle", &["Ganon's Tower"]),
];

/// How location names start, for a location nothing else knows.
const PREFIXES: [(&str, &str); 38] = [
    ("KF ", "Kokiri Forest"),
    ("LW ", "Lost Woods"),
    ("Deku Theater ", "Lost Woods"),
    ("SFM ", "Sacred Forest Meadow"),
    ("HF ", "Hyrule Field"),
    ("LH ", "Lake Hylia"),
    ("GV ", "Gerudo Valley"),
    ("GF ", "Gerudo Fortress"),
    ("Hideout ", "Gerudo Fortress"),
    ("Wasteland ", "Haunted Wasteland"),
    ("Colossus ", "Desert Colossus"),
    ("DC ", "Desert Colossus"),
    ("Market ", "Market"),
    ("ToT ", "Temple of Time"),
    ("HC ", "Hyrule Castle"),
    ("OGC ", "Outside Ganon's Castle"),
    ("Kak ", "Kakariko Village"),
    ("Graveyard ", "Graveyard"),
    ("DMT ", "Death Mountain Trail"),
    ("DMC ", "Death Mountain Crater"),
    ("GC ", "Goron City"),
    ("ZR ", "Zora's River"),
    ("ZD ", "Zora's Domain"),
    ("ZF ", "Zora's Fountain"),
    ("LLR ", "Lon Lon Ranch"),
    ("Deku Tree ", "Deku Tree"),
    ("Dodongos Cavern ", "Dodongo's Cavern"),
    ("Jabu Jabus Belly ", "Jabu Jabu's Belly"),
    ("Forest Temple ", "Forest Temple"),
    ("Fire Temple ", "Fire Temple"),
    ("Water Temple ", "Water Temple"),
    ("Shadow Temple ", "Shadow Temple"),
    ("Spirit Temple ", "Spirit Temple"),
    ("Bottom of the Well ", "Bottom of the Well"),
    ("Ice Cavern ", "Ice Cavern"),
    ("Gerudo Training Ground ", "Gerudo Training Ground"),
    ("Ganons Castle ", "Ganon's Castle"),
    ("Ganons Tower ", "Ganon's Castle"),
];

fn key(s: &str) -> String {
    let k: String = s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    k.strip_prefix("the").map(str::to_string).unwrap_or(k)
}

/// The area a spelling of a place means.
pub fn canon(raw: &str) -> Option<&'static str> {
    let k: String = key(raw);
    AREAS.iter().find(|(name, other)| key(name) == k || other.iter().any(|o| key(o) == k)).map(|(name, _)| *name)
}

fn by_prefix(loc: &str) -> Option<&'static str> {
    PREFIXES.iter().find(|(p, _)| loc.starts_with(p)).and_then(|(_, a)| canon(a))
}

/// The area a name starts with or spells: "Dodongos Cavern Staircase", "Forest Temple".
pub fn of_text(text: &str) -> Option<&'static str> {
    canon(text).or_else(|| by_prefix(&format!("{text} ")))
}

fn own(w: &World, r: RegionId) -> Option<&'static str> {
    let g = &w.regions[r];
    g.dungeon.as_deref().and_then(canon).or_else(|| g.hint.as_deref().and_then(canon))
}

fn named(w: &World, r: RegionId) -> bool {
    w.regions[r].dungeon.is_some() || w.regions[r].hint.is_some()
}

/// The area of every region of a world. A region that names no area of its own (a house, a
/// grotto, a boss room) is in the area its doors lead back to: the nearest regions with an area
/// that reach it. When those disagree (the same grotto under two areas) it has none.
pub fn regions(w: &World) -> Vec<Option<&'static str>> {
    let mut into: Vec<Vec<RegionId>> = vec![Vec::new(); w.regions.len()];
    for e in &w.exits {
        into[e.to].push(e.from);
    }
    (0..w.regions.len())
        .map(|r| {
            if named(w, r) {
                return own(w, r);
            }
            let mut seen: Vec<bool> = vec![false; w.regions.len()];
            seen[r] = true;
            let mut edge: Vec<RegionId> = vec![r];
            while !edge.is_empty() {
                let mut found: Vec<&'static str> = Vec::new();
                let mut next: Vec<RegionId> = Vec::new();
                for &x in &edge {
                    for &p in &into[x] {
                        if std::mem::replace(&mut seen[p], true) {
                            continue;
                        }
                        if named(w, p) {
                            found.extend(own(w, p));
                        } else {
                            next.push(p);
                        }
                    }
                }
                found.sort_unstable();
                found.dedup();
                match found.len() {
                    0 => edge = next,
                    1 => return Some(found[0]),
                    _ => return None,
                }
            }
            None
        })
        .collect()
}

/// The area of every location of a world.
pub fn atlas(w: &World) -> BM<String, &'static str> {
    let rs: Vec<Option<&'static str>> = regions(w);
    w.locs.iter().filter_map(|l| rs[l.region].map(|a| (l.name.clone(), a))).collect()
}

/// The areas of the plain world: the regions do not move with the settings, and a location a
/// setting adds is known by the catalog or by its name.
fn plain(d: &Data) -> &'static BM<String, &'static str> {
    static MAP: OnceLock<BM<String, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| crate::slice::logic::world(d).map(|w| atlas(&w)).unwrap_or_default())
}

/// The area the catalog, the menu scrubs or the name of a location give.
fn told(d: &Data, loc: &str) -> Option<&'static str> {
    crate::scrubs_b::logic::area(loc).and_then(canon).or_else(|| d.cat.by_name(loc).and_then(|l| canon(&l.area))).or_else(|| by_prefix(loc))
}

pub fn area_of(d: &Data, loc: &str) -> Option<String> {
    told(d, loc).or_else(|| plain(d).get(loc).copied()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet as BS;

    #[test]
    fn every_spelling_of_a_place_is_one_area() {
        for (a, b) in [
            ("Gerudo's Fortress", "the Gerudo Fortress"),
            ("GERUDO_FORTRESS", "the Gerudo Fortress"),
            ("THIEVES_HIDEOUT", "the Gerudo Fortress"),
            ("Thieves' Hideout", "the Gerudo Fortress"),
            ("Death Mountain", "Death Mountain Trail"),
            ("DEATH_MOUNTAIN_TRAIL", "Death Mountain Trail"),
            ("Zora River", "Zora's River"),
            ("ZORA_RIVER", "Zora's River"),
            ("Zoras Fountain", "Zora's Fountain"),
            ("Ganons Castle", "Ganon's Castle"),
            ("Ganon's Tower", "Ganon's Castle"),
            ("Dodongos Cavern", "Dodongo's Cavern"),
            ("Jabu Jabus Belly", "Jabu Jabu's Belly"),
            ("OUTSIDE_GANONS_CASTLE", "the area outside Ganon's Castle"),
            ("CASTLE_GROUNDS", "Hyrule Castle"),
            ("Lost Woods", "the Lost Woods"),
            ("the Lost Woods", "the Lost Woods"),
        ] {
            assert_eq!(canon(a), Some(b), "{a}");
        }
        assert_eq!(canon("ROOT"), None);
        assert_eq!(canon("Nowhere"), None);
        let names: BS<String> = AREAS.iter().flat_map(|(n, o)| std::iter::once(*n).chain(o.iter().copied())).map(key).collect();
        assert_eq!(names.len(), AREAS.iter().map(|(_, o)| 1 + o.len()).sum::<usize>(), "a spelling means two areas");
        for (p, a) in PREFIXES {
            assert!(canon(a).is_some(), "{p}");
        }
    }

    #[test]
    fn every_area_the_catalog_and_the_logic_name_is_known() {
        let d: Data = Data::load().unwrap();
        for l in &d.cat.locs {
            assert!(canon(&l.area).is_some(), "{} is in {}", l.name, l.area);
        }
        let w: World = crate::slice::logic::world(&d).unwrap();
        for r in &w.regions {
            for n in r.dungeon.iter().chain(r.hint.iter()) {
                assert!(canon(n).is_some() || n == "ROOT", "{} names {n}", r.name);
            }
        }
    }

    /// Every location the logic can ask for has an area, and where the logic's region says another
    /// area than the catalog or the name, it is one of the few looked at here.
    #[test]
    fn every_location_has_one_area() {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world(&d).unwrap();
        let rs: Vec<Option<&'static str>> = regions(&w);
        let mut lost: Vec<String> = Vec::new();
        let mut split: BS<String> = BS::new();
        for &l in &w.real {
            let name: &str = &w.locs[l].name;
            let root: bool = w.regions[w.locs[l].region].hint.as_deref() == Some("ROOT");
            let Some(a) = area_of(&d, name) else {
                if !root {
                    lost.push(format!("{name} in {}", w.regions[w.locs[l].region].name));
                }
                continue;
            };
            assert!(AREAS.iter().any(|x| x.0 == a), "{name}: {a}");
            match rs[w.locs[l].region] {
                Some(r) if r != a && !MOVED.contains(&name) => {
                    split.insert(format!("{name}: the logic says {r}, its name or the catalog {a}"));
                }
                None if !root && told(&d, name).is_none() => lost.push(format!("{name} in {}", w.regions[w.locs[l].region].name)),
                _ => {}
            }
        }
        assert!(lost.is_empty(), "no area:
{}", lost.join("
"));
        assert!(split.is_empty(), "two areas:
{}", split.into_iter().collect::<Vec<String>>().join("
"));
        for (n, want) in [
            ("Song from Impa", "Hyrule Castle"),
            ("Sheik in Forest", "the Sacred Forest Meadow"),
            ("Sheik at Colossus", "the Desert Colossus"),
            ("Sheik in Ice Cavern", "the Ice Cavern"),
            ("Song from Royal Familys Tomb", "the Graveyard"),
            ("Hideout Gerudo Membership Card", "the Gerudo Fortress"),
            ("GF Top Chest", "the Gerudo Fortress"),
            ("GF HBA 1500 Points", "the Gerudo Fortress"),
            ("Deku Theater Mask of Truth", "the Lost Woods"),
            ("OGC Great Fairy Reward", "the area outside Ganon's Castle"),
            ("DMT Biggoron", "Death Mountain Trail"),
            ("DMT Chest", "Death Mountain Trail"),
            ("ZR Frogs Ocarina Game", "Zora's River"),
            ("Ganons Tower Boss Key Chest", "Ganon's Castle"),
            ("Deku Tree Queen Gohma Heart", "the Deku Tree"),
            ("Kak 30 Gold Skulltula Reward", "Kakariko Village"),
        ] {
            assert_eq!(area_of(&d, n).as_deref(), Some(want), "{n}");
        }
    }

    /// Locations the logic reaches from the neighbouring area. Where they stand, which is what
    /// their name and the catalog say, is what a hint means.
    const MOVED: [&str; 5] = ["LW Bridge Bean Chest Above Scrub", "ToT Gossip Stone (Left)", "ToT Gossip Stone (Left-Center)", "ToT Gossip Stone (Right)", "ToT Gossip Stone (Right-Center)"];
}
