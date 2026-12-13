//! The places the music shuffle moves, for the music editor: each is the track slot (key) of one
//! or more music events, with a readable name, the editor group it shows in, its kind of track,
//! and whether its own track can be given to other places (a looping track that is not an
//! ambience part). The test `the_place_table_matches_the_game` keeps this list equal to what
//! `cosmetic::places_of` reads from the game files.

pub struct Spot {
    pub key: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub kind: &'static str,
    pub gives: bool,
}

const TOWNS: &str = "Towns and fields";
const DUNGEONS: &str = "Dungeons";
const INSIDE: &str = "Houses, shops and shrines";
const FIGHTS: &str = "Battle and boss";
const FANFARES: &str = "Fanfares";

pub const GROUPS: [&str; 5] = [TOWNS, DUNGEONS, INSIDE, FIGHTS, FANFARES];

const fn s(key: &'static str, label: &'static str, group: &'static str, kind: &'static str, gives: bool) -> Spot {
    Spot { key, label, group, kind, gives }
}

pub const SPOTS: &[Spot] = &[
    s("BGM_SEQ_FIELDRA0", "Hyrule Field", TOWNS, "theme", false),
    s("BGM_HyruleField_RA0_Garden", "Hyrule Field, castle side", TOWNS, "theme", false),
    s("BGM_HyruleField_RA0_ZoraFountain", "Hyrule Field, Zora's River side", TOWNS, "theme", false),
    s("BGM_Horse_MainLoop", "Riding Epona", TOWNS, "theme", true),
    s("BGM_Kokiri_Daytime_01", "Kokiri Forest", TOWNS, "theme", false),
    s("BGM_SacredForestMeadow", "Sacred Forest Meadow", TOWNS, "theme", true),
    s("BGM_Market_DayTime_01", "Market", TOWNS, "theme", false),
    s("BGM_HyruleGarden", "Hyrule Castle grounds", TOWNS, "theme", true),
    s("BGM_ZeldaGarden", "Castle Courtyard", TOWNS, "theme", true),
    s("BGM_KakarikoVillage_Child_Daytime_01", "Kakariko Village, child", TOWNS, "theme", false),
    s("BGM_KakarikoVillage_Adult_Daytime_01", "Kakariko Village, adult", TOWNS, "theme", false),
    s("BGM_LonLonRanch_Morning", "Lon Lon Ranch", TOWNS, "theme", false),
    s("BGM_GoronCity", "Goron City", TOWNS, "theme", true),
    s("BGM_ZoraDomain", "Zora's Domain", TOWNS, "theme", true),
    s("BGM_ZoraDomain_Frozen", "Zora's Domain, frozen", TOWNS, "theme", true),
    s("BGM_GerudoFortress_Daytime_01", "Gerudo's Fortress", TOWNS, "theme", false),
    s("BGM_InsideTheDekuTree_Melody_01", "Inside the Deku Tree", DUNGEONS, "theme", false),
    s("BGM_Dungeon_Pad", "Dodongo's Cavern and other dungeons", DUNGEONS, "theme", false),
    s("BGM_InsideJabuJabuBelly_Main", "Inside Jabu-Jabu's Belly", DUNGEONS, "theme", false),
    s("BGM_ForestTemple", "Forest Temple", DUNGEONS, "theme", true),
    s("BGM_FireTemple_Main", "Fire Temple", DUNGEONS, "theme", false),
    s("BGM_WaterTemple", "Water Temple", DUNGEONS, "theme", true),
    s("BGM_ShadowTemple", "Shadow Temple", DUNGEONS, "theme", true),
    s("BGM_SpiritTemple_Loop", "Spirit Temple", DUNGEONS, "theme", true),
    s("BGM_BottomOfTheWell", "Bottom of the Well", DUNGEONS, "theme", true),
    s("BGM_IceCavern_01", "Ice Cavern", DUNGEONS, "theme", false),
    s("BGM_GanonTower_Organ_01", "Ganon's Tower", DUNGEONS, "theme", false),
    s("BGM_InsideGanonCastle", "Inside Ganon's Castle", DUNGEONS, "theme", false),
    s("BGM_House", "Houses", INSIDE, "theme", true),
    s("BGM_Drugstore", "Potion Shop", INSIDE, "theme", true),
    s("BGM_Shop_Desert", "Shops", INSIDE, "theme", true),
    s("BGM_Shop_ScrubBusiness", "Business Scrubs", INSIDE, "theme", true),
    s("BGM_MiniGame", "Minigames", INSIDE, "theme", true),
    s("BGM_GreatFairyFountain", "Great Fairy Fountain", INSIDE, "theme", true),
    s("BGM_GreatFairyFountain_NoIntro", "Fairy Fountain, no intro", INSIDE, "theme", true),
    s("BGM_WindmillHouse_Child", "Windmill, child", INSIDE, "theme", true),
    s("BGM_WindmillHouse_Adult", "Windmill, adult", INSIDE, "theme", true),
    s("BGM_ShrineOfTime_Child", "Temple of Time, child", INSIDE, "theme", true),
    s("BGM_ShrineOfTime_Adult", "Temple of Time, adult", INSIDE, "theme", true),
    s("BGM_EnemyBattle", "Enemy battle", FIGHTS, "battle", true),
    s("BGM_FishingBattle", "Fishing, a fish on the line", FIGHTS, "battle", true),
    s("BGM_MiddleBoss", "Mini-boss", FIGHTS, "boss", true),
    s("BGM_DungeonBoss", "Boss battle", FIGHTS, "boss", true),
    s("BGM_DungeonBoss_Dinasour", "King Dodongo", FIGHTS, "boss", true),
    s("BGM_DungeonBoss_Volvagia_Main", "Volvagia", FIGHTS, "boss", true),
    s("BGM_DungeonBoss_Ganondorf", "Ganondorf", FIGHTS, "boss", true),
    s("BGM_ItemGet_Small", "Item get, small", FANFARES, "fanfare", true),
    s("BGM_ItemGet_Medium", "Item get, medium", FANFARES, "fanfare", true),
    s("BGM_ItemGet_Large", "Item get, large", FANFARES, "fanfare", true),
    s("BGM_HeartGet", "Heart Container get", FANFARES, "fanfare", true),
    s("BGM_SpiritStoneGet", "Spiritual Stone get", FANFARES, "fanfare", true),
    s("BGM_MedalGet", "Medallion get", FANFARES, "fanfare", true),
    s("BGM_ReadRiddle", "Puzzle solved", FANFARES, "fanfare", true),
    s("BGM_ReadRiddle_Small", "Puzzle solved, small", FANFARES, "fanfare", true),
    s("BGM_Appear", "Something appears", FANFARES, "fanfare", true),
    s("BGM_FinaleJingle", "Boss cleared", FANFARES, "fanfare", true),
    s("BGM_GameOver", "Game over", FANFARES, "fanfare", true),
];

pub fn spot(key: &str) -> Option<&'static Spot> {
    SPOTS.iter().find(|s| s.key == key)
}

/// How long the game's fanfares play, in seconds (the test `fanfare_lengths_match_the_game`
/// keeps them true).
const FANFARE_SECONDS: [(&str, f64); 11] = [
    ("BGM_ItemGet_Small", 1.79),
    ("BGM_ItemGet_Medium", 3.94),
    ("BGM_ItemGet_Large", 4.01),
    ("BGM_HeartGet", 4.0),
    ("BGM_SpiritStoneGet", 15.33),
    ("BGM_MedalGet", 11.7),
    ("BGM_ReadRiddle", 1.98),
    ("BGM_ReadRiddle_Small", 1.33),
    ("BGM_Appear", 6.13),
    ("BGM_FinaleJingle", 8.5),
    ("BGM_GameOver", 7.1),
];

/// How long the game fanfare `key` plays, in seconds.
pub fn fanfare_seconds(key: &str) -> Option<f64> {
    FANFARE_SECONDS.iter().find(|(k, _)| *k == key).map(|x| x.1)
}

/// The longest a fanfare may play at a fanfare place, in seconds: half as long again as the
/// place's own, and a second. A fanfare holds up the music and the game until it ends, so a
/// short jingle (an item, a solved puzzle) never gets a long one.
pub fn fanfare_room(place: &str) -> Option<f64> {
    fanfare_seconds(place).map(|s| s * 1.5 + 1.0)
}

/// Whether a fanfare `seconds` long fits at the fanfare place `place`. A length or a place
/// that is not known fits.
pub fn fanfare_fits(place: &str, seconds: Option<f64>) -> bool {
    match (fanfare_room(place), seconds) {
        (Some(room), Some(s)) => s <= room,
        _ => true,
    }
}

/// Song titles for game tracks whose place name reads badly as a title.
const TITLES: [(&str, &str); 9] = [
    ("BGM_Dungeon_Pad", "Dungeon"),
    ("BGM_House", "House"),
    ("BGM_Shop_Desert", "Shop"),
    ("BGM_Shop_ScrubBusiness", "Business Scrub"),
    ("BGM_MiniGame", "Minigame"),
    ("BGM_GreatFairyFountain_NoIntro", "Fairy Fountain"),
    ("BGM_EnemyBattle", "Battle"),
    ("BGM_FishingBattle", "Fishing Battle"),
    ("BGM_DungeonBoss", "Boss Battle"),
];

/// The title of the game track `key`, as the song card shows it: its place name, or a better
/// title where the place name is a list of places.
pub fn title(key: &str) -> String {
    if let Some((_, t)) = TITLES.iter().find(|(k, _)| *k == key) {
        return t.to_string();
    }
    spot(key).map_or_else(|| key.trim_start_matches("BGM_").replace('_', " "), |s| s.label.to_string())
}

/// Whether `track` may play at `place`: its own track, a game track whose own place gives it
/// and is of the same sort (fanfare or not), or a pack song at a place that is not a fanfare.
pub fn fits(place: &str, track: &str, songs: &std::collections::BTreeSet<String>) -> bool {
    let Some(p) = spot(place) else {
        return false;
    };
    if track == place {
        return true;
    }
    if songs.contains(track) {
        return crate::music_pack::is_fanfare(track) == (p.kind == "fanfare");
    }
    spot(track).is_some_and(|t| t.gives && (t.kind == "fanfare") == (p.kind == "fanfare"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet as BS;

    #[test]
    fn every_place_is_listed_once_in_a_known_group() {
        let keys: BS<&str> = SPOTS.iter().map(|s| s.key).collect();
        assert_eq!(keys.len(), SPOTS.len());
        assert!(SPOTS.iter().all(|s| GROUPS.contains(&s.group)));
        let songs: BS<String> = ["BGM_OOTRR_Song".to_string()].into_iter().collect();
        assert!(fits("BGM_Kokiri_Daytime_01", "BGM_GoronCity", &songs));
        assert!(fits("BGM_Kokiri_Daytime_01", "BGM_Kokiri_Daytime_01", &songs));
        assert!(fits("BGM_Kokiri_Daytime_01", "BGM_OOTRR_Song", &songs));
        assert!(fits("BGM_GoronCity", "BGM_DungeonBoss", &songs));
        assert!(!fits("BGM_GoronCity", "BGM_Market_DayTime_01", &songs), "an area made of parts gives no track");
        assert!(!fits("BGM_GoronCity", "BGM_GameOver", &songs));
        assert!(!fits("BGM_GameOver", "BGM_OOTRR_Song", &songs));
        assert!(fits("BGM_GameOver", "BGM_HeartGet", &songs));
        assert!(!fits("BGM_Nowhere", "BGM_GoronCity", &songs));
    }

    #[test]
    fn short_fanfare_places_take_only_short_fanfares() {
        let fits = |place: &str, track: &str| fanfare_fits(place, fanfare_seconds(track));
        assert!(fits("BGM_ItemGet_Small", "BGM_ReadRiddle"));
        assert!(!fits("BGM_ItemGet_Small", "BGM_ItemGet_Large"));
        assert!(!fits("BGM_ReadRiddle_Small", "BGM_SpiritStoneGet"));
        assert!(fits("BGM_MedalGet", "BGM_SpiritStoneGet"));
        assert!(fanfare_fits("BGM_ItemGet_Small", None), "a song not yet measured");
        let fanfares: Vec<&Spot> = SPOTS.iter().filter(|s| s.kind == "fanfare").collect();
        assert_eq!(fanfares.len(), FANFARE_SECONDS.len());
        for p in &fanfares {
            let room: usize = fanfares.iter().filter(|t| t.key != p.key && fits(p.key, t.key)).count();
            assert!(room >= 2, "{} has {room} fanfares to trade with", p.key);
        }
    }

    #[test]
    fn fanfare_lengths_match_the_game() {
        let Ok(root) = ootrr_game::test_romfs::env_var() else {
            return;
        };
        let root: std::path::PathBuf = std::path::PathBuf::from(root);
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&root).unwrap();
        for (k, secs) in FANFARE_SECONDS {
            let head: Vec<u8> = rf.head(&format!("Sound/Resource/Stream/{k}.bwav"), 0x50).unwrap();
            let game: f64 = crate::music_pack::bwav::seconds(&head).unwrap();
            assert!((game - secs).abs() < 0.01, "{k}: {game}");
        }
    }

    #[test]
    fn titles_come_from_the_place_names_or_the_better_titles() {
        assert_eq!(title("BGM_GoronCity"), "Goron City");
        assert_eq!(title("BGM_Dungeon_Pad"), "Dungeon");
        assert_eq!(title("BGM_Something_Else"), "Something Else");
        assert!(TITLES.iter().all(|(k, _)| spot(k).is_some()), "every better title is for a listed place");
    }

    #[test]
    fn the_place_table_matches_the_game() {
        let Ok(root) = ootrr_game::test_romfs::env_var() else {
            return;
        };
        let root: std::path::PathBuf = std::path::PathBuf::from(root);
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let game: Vec<(String, &str, bool)> = crate::cosmetic::places_of(&root).unwrap().into_iter().map(|p| (p.key, p.kind, p.gives)).collect();
        let mut ours: Vec<(String, &str, bool)> = SPOTS.iter().map(|s| (s.key.to_string(), s.kind, s.gives)).collect();
        ours.sort();
        assert_eq!(ours, game);
    }
}
