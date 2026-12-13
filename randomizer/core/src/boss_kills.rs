use crate::boss_shuffle::arena::{exp, Arena, Ask, ARENAS};
use crate::start_defaults::Edit;

pub const DODONGO: &str = "OOTRR_DefeatedDodongo_Exp";
pub const BARINADE: &str = "OOTRR_DefeatedBarinade_Exp";
pub const BONGO: &str = "OOTRR_DefeatedBongoBongo_Exp";
pub const TWINROVA: &str = "OOTRR_DefeatedTwinrova_Exp";
pub const ALL: [(&str, &str); 4] = [("Dodongo", DODONGO), ("Barinade", BARINADE), ("BongoBongo", BONGO), ("Twinrova", TWINROVA)];

const READ_EXP: i32 = 10;
const READ_BOOL: i32 = 0;
const AND: i32 = 3;
const NOT: i32 = 5;

pub fn edits() -> Vec<Edit> {
    ALL.iter()
        .filter_map(|(tag, name)| {
            let a: &Arena = ARENAS.iter().find(|a| a.tag == *tag)?;
            Some(Edit::NewExp(name.to_string(), vec![(READ_EXP, format!("{}_IsAfter_{}_Exp", a.quest, a.steps[1]))]))
        })
        .collect()
}

pub fn moved_edits(moved: &[usize]) -> Vec<Edit> {
    moved
        .iter()
        .filter_map(|b| {
            let tag: &str = ARENAS.get(*b)?.tag;
            let (_, name) = ALL.iter().find(|(t, _)| *t == tag)?;
            Some(Edit::Exp(name.to_string(), vec![(READ_EXP, exp(tag, Ask::After, 1))]))
        })
        .collect()
}

pub fn both(a: &str, b: &str, played: &str) -> Vec<(i32, String)> {
    vec![(READ_EXP, a.to_string()), (READ_EXP, b.to_string()), (AND, String::new()), (READ_BOOL, played.to_string()), (NOT, String::new()), (AND, String::new())]
}

pub fn lacs() -> Edit {
    Edit::Exp(crate::medal_gate::LACS_EXP.to_string(), both(BONGO, TWINROVA, crate::medal_gate::LACS_PLAYED))
}

pub fn bridge() -> Edit {
    Edit::Exp(crate::rainbow_bridge::BRIDGE_EXP.to_string(), both(BONGO, TWINROVA, crate::rainbow_bridge::PLAYED))
}
