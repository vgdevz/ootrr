use crate::difficulty::extras::{EXT, ROOM};
use crate::difficulty::wake;

pub const SAFE_BAND: f32 = 12.0;
pub const ARRIVAL_ANCHOR: &str = "DestinationAnchor";
pub const ARRIVAL_NAMES: &[&str] = &["FieldDungeonEntranceGo", "SwapRestartPosAnchor", "HidingHole_HoleExit", "HidingHole_HoleEntrance", "HidingHole_FieldExitGo", "HidingHole_FieldEntranceGo", "PlayerPos", "ReturnHome", "HidingHoleCoverDisappearStrom_SafePosition"];
pub const ARRIVALS: &[&str] = &["StartPos", "AbilityChangeAreaForSceneChange", "ChangeBancBeforehandAnchor", "Obj_WarpPoint_A_01", "FieldAndDungeonEntranceEventRequestActor", "MapIconEntranceAnchor"];

pub const SKIP_MAPS: &[&str] = &[
    "Market_Child",
    "HyruleCastle",
    "GerudoFortress_Adult",
    "ZoraDomain_Child",
    "ZoraDomain_Adult",
    "ZoraDomain_Adult_Alternative",
    "GoronCity_Child",
    "GoronCity_Adult",
    "CrumblingGanonCastle",
    "SageRoom",
    "GerudoTrainingGround",
    "FinalBattleField",
    "HountedWasteland_Child",
    "DreamWorld",
];

pub const PEACEFUL: &[&str] = &["KokiriForest_Child", "KakarikoVillage_Child", "KakarikoVillage_Adult", "KakarikoVillage_Adult_Alternative"];
pub const BIG: &[&str] = &["Enemy_LikeLike", "Enemy_Wolfos", "Enemy_Stalfos", "Enemy_Dinolfos", "Enemy_Dodongo", "Enemy_ReDead", "Enemy_IronKnuckle", "Enemy_Moblin", "Enemy_Floormaster", "Enemy_Amos", "Enemy_Gibdo", "Enemy_DeadHand", "Enemy_Lizalfos"];
pub const SKIP_PREFIX: &[&str] = &["Demo_"];
pub const FIGHT_SKIP: &[&str] = &["Gold", "Scrub", "DungeonBoss", "_Dictionary", "Haribote", "Attention", "Manager", "Performer"];
pub const BOSSY: &[&str] = &["Enemy_DungeonBoss", "Enemy_MiddleBoss"];
pub const TEMPLATE_KEYS: &[&str] = &["Dynamic", "Gyaml", "Hash", "Phive", "Rotate", "SRTHash", "Translate"];
pub const DROP_KEYS: &[&str] = &["Event", "GameData", "Drop__DropActor", ROOM];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Flat,
    Gentle,
    Any,
    Fly,
    Water,
    Ceiling,
    Sand,
    Mini,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    pub gyaml: &'static str,
    pub class: Class,
    pub fun: u32,
    pub lift: f32,
    pub group: u32,
    pub away: bool,
}

const fn k(gyaml: &'static str, class: Class, fun: u32, lift: f32, group: u32, away: bool) -> Kind {
    Kind { gyaml, class, fun, lift, group, away }
}

pub const KINDS: &[Kind] = &[
    k("Enemy_Stalfos", Class::Mini, 3, 0.0, 1, false),
    k("Enemy_Dinolfos", Class::Mini, 3, 0.0, 2, false),
    k("Enemy_IronKnuckle_Silver", Class::Mini, 2, 0.0, 1, true),
    k("Enemy_Wolfos_White", Class::Mini, 2, 0.0, 1, false),
    k("Enemy_Wolfos", Class::Flat, 3, 0.0, 3, false),
    k("Enemy_Floormaster", Class::Flat, 2, 0.0, 1, false),
    k("Enemy_Dodongo", Class::Flat, 2, 0.0, 2, false),
    k("Enemy_Amos", Class::Flat, 1, 0.0, 2, false),
    k("Enemy_LikeLike", Class::Gentle, 3, 0.0, 2, true),
    k("Enemy_ReDead", Class::Gentle, 1, 0.0, 3, false),
    k("Enemy_BabyDodongo", Class::Gentle, 2, 0.0, 4, true),
    k("Enemy_TorchSlug", Class::Gentle, 1, 0.0, 2, false),
    k("Enemy_Dekubaba", Class::Gentle, 2, 0.0, 3, false),
    k("Enemy_Tektite_Red", Class::Any, 3, 0.0, 4, false),
    k("Enemy_Tektite_Blue", Class::Any, 2, 0.0, 3, false),
    k("Enemy_Skullwalltula", Class::Any, 1, 0.0, 3, true),
    k("Enemy_Keese", Class::Fly, 3, 3.5, 5, true),
    k("Enemy_Keese_Ice", Class::Fly, 1, 3.5, 4, true),
    k("Enemy_Keese_Fire", Class::Fly, 3, 3.0, 1, false),
    k("Enemy_Guay_Fixed", Class::Fly, 2, 6.0, 4, true),
    k("Enemy_Poe", Class::Fly, 2, 0.0, 2, false),
    k("Enemy_Bubble_Green", Class::Fly, 1, 1.5, 2, false),
    k("Enemy_Bubble_Red", Class::Fly, 1, 1.5, 2, false),
    k("Enemy_Shabom_AlwaysRespawn", Class::Fly, 1, 2.0, 3, true),
    k("Enemy_Biri", Class::Fly, 1, 2.0, 3, false),
    k("Enemy_Octorok", Class::Water, 2, 0.0, 3, false),
    k("Enemy_Skulltula", Class::Ceiling, 2, 4.5, 1, false),
    k("Enemy_Wallmaster", Class::Ceiling, 2, 4.0, 1, false),
    k("Enemy_Leever_Fixed", Class::Sand, 3, 0.0, 4, true),
];

pub const NEVER: &[&str] = &[
    "Enemy_DungeonBoss",
    "Enemy_MiddleBoss",
    "Enemy_DeadHand",
    "Enemy_Gibdo",
    "Enemy_Bubble_Blue",
    "Enemy_Poe_Big",
    "Enemy_Poe_Hyrule",
    "Enemy_Poe_Amy",
    "Enemy_Poe_Beth",
    "Enemy_Poe_Joelle",
    "Enemy_Moblin",
    "Enemy_Scrub",
    "Enemy_Skulltula_Gold",
    "Enemy_Peahat",
    "Enemy_Gohma",
    "Enemy_Tentacle",
    "Enemy_Anubis",
    "Enemy_Beamos",
    "Enemy_CrazyFloorTile",
    "Enemy_TrickyDoor",
    "Enemy_FlyingPot",
    "Enemy_Lizalfos",
    "Enemy_IronKnuckle_White",
    "Enemy_IronKnuckle_Black",
    "Enemy_Spike",
    "Enemy_Stinger",
    "Enemy_ShellBlade",
    "Enemy_Bari",
    "Enemy_Tailpasaran",
    "Enemy_Stalchild",
    "Enemy_Floormaster_Little",
    "Enemy_SkullKid",
    "Enemy_Leever_Big",
    "Enemy_Shabom_BigOctoChild",
    "Enemy_Freezard",
];

pub fn limits(c: Class) -> (f32, f32, f32) {
    match c {
        Class::Flat => (10.0, 2.0, 2.5),
        Class::Mini => (8.0, 3.0, 4.0),
        Class::Gentle => (20.0, 1.5, 2.0),
        Class::Any | Class::Sand => (32.0, 1.0, 1.0),
        Class::Fly => (45.0, 0.0, 3.0),
        Class::Ceiling => (20.0, 1.0, 1.5),
        Class::Water => (90.0, 0.0, 0.0),
    }
}

pub fn big(g: &str) -> bool {
    BIG.iter().any(|b| g.starts_with(b))
}

pub fn fighting(g: &str) -> bool {
    g.starts_with("Enemy_") && !FIGHT_SKIP.iter().any(|s| g.contains(s))
}

pub fn map_of(file: &str) -> Option<String> {
    let n: &str = file.rsplit('/').next()?;
    let n: &str = n.strip_suffix(EXT)?;
    n.strip_suffix("_Static").or_else(|| n.strip_suffix("_Dynamic")).map(|s| s.to_string())
}

pub fn wanted(map: &str) -> bool {
    !SKIP_PREFIX.iter().any(|p| map.starts_with(p)) && !SKIP_MAPS.contains(&map) && !PEACEFUL.contains(&map)
}

pub fn flat_gap(a: [f32; 3], p: [f32; 3]) -> Option<f32> {
    if (a[1] - p[1]).abs() >= SAFE_BAND {
        return None;
    }
    Some((a[0] - p[0]).hypot(a[2] - p[2]))
}

pub fn nearest_arrival(arrivals: &[[f32; 3]], p: [f32; 3]) -> f32 {
    arrivals.iter().filter_map(|a| flat_gap(*a, p)).fold(f32::MAX, f32::min)
}

pub fn wake_kind() -> &'static str {
    wake::PACK.trim_start_matches("Pack/Actor/").trim_end_matches(".pack.zs")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_class_table_is_sane() {
        for k in KINDS {
            assert!(k.gyaml.starts_with("Enemy_") && k.fun > 0 && k.group >= 1 && k.lift >= 0.0, "{}", k.gyaml);
            assert!(!NEVER.iter().any(|n| k.gyaml == *n || (k.gyaml.starts_with(n) && !KINDS.iter().any(|o| o.gyaml == *n))), "{} is on the never list", k.gyaml);
            assert!(!k.gyaml.contains("Lizalfos") && !k.gyaml.contains("DeadHand") && !k.gyaml.contains("Gold"), "{}", k.gyaml);
        }
        assert_eq!(KINDS.iter().map(|k| k.gyaml).collect::<std::collections::BTreeSet<&str>>().len(), KINDS.len());
        assert_eq!(wake_kind(), "Enemy_IronKnuckle_Silver");
        let (f, _, _): (f32, f32, f32) = limits(Class::Flat);
        let (gs, _, _): (f32, f32, f32) = limits(Class::Gentle);
        let (a, _, _): (f32, f32, f32) = limits(Class::Any);
        assert!(limits(Class::Mini).0 <= f && f < gs && gs < a);
    }

    #[test]
    fn map_names_come_from_file_names() {
        assert_eq!(map_of("Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs"), Some("HyruleField_Child".to_string()));
        assert_eq!(map_of("Banc/DodongoCavern/DodongoCavern_Dynamic.bcett.byml.zs"), Some("DodongoCavern".to_string()));
        assert!(!wanted("Market_Child") && !wanted("Demo_ShootingLocation_Tapestry_ED") && wanted("HyruleField_Adult"));
    }
}
