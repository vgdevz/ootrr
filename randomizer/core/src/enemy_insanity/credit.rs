use std::collections::BTreeMap as BM;

use crate::enemy_insanity::check::is_check;
use crate::error::Res;
use crate::pot_slice::pickup;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::key_spots::{placeable, Spot};
use crate::world::{LocId, World};

pub const POOL: &str = "Rupees (5)";

pub fn is_loc(name: &str) -> bool {
    is_check(name)
}

pub fn vanilla(name: &str) -> Option<&'static str> {
    is_loc(name).then_some(POOL)
}

pub fn add(w: &World, free: &mut Vec<LocId>) -> usize {
    let mut n: usize = 0;
    for l in &w.real {
        if is_loc(&w.locs[*l].name) {
            free.push(*l);
            n += 1;
        }
    }
    n
}

pub fn at(d: &Data, name: &str, item: &str) -> Option<bool> {
    is_loc(name).then(|| pickup::of(item).is_some() || placeable(d, item, Spot::Pot))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub loc: String,
    pub item: String,
    pub actor: String,
}

pub fn items(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Res<Vec<Item>> {
    let mut out: Vec<Item> = Vec::new();
    for (loc, item) in seed.placements.iter().filter(|(l, _)| is_loc(l)) {
        let actor: String = match seed.drops.get(loc) {
            Some(a) => a.clone(),
            None => crate::pot_slice::targets::actor_of(d, loc, item, fixed)?,
        };
        out.push(Item { loc: loc.clone(), item: item.clone(), actor });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn an_enemy_check_has_a_blue_rupee_and_takes_only_items_with_a_world_pickup() {
        let d: Data = Data::load().unwrap();
        let name: &str = "Hyrule Field Enemy 4";
        assert_eq!(vanilla(name), Some(POOL));
        assert_eq!(d.vanilla_of(name), Some(POOL));
        assert_eq!(d.vanilla_of("KF Midos Top Left Chest"), Some("Rupees (5)"));
        assert_eq!(vanilla("KF Outside House of Twins Pot 1"), None);
        assert!(crate::pot_slice::targets::is_loc(&d, name) && crate::pot_slice::targets::is_loc(&d, "KF Outside House of Twins Pot 1"));
        assert!(!crate::pot_slice::targets::is_loc(&d, "KF Midos Top Left Chest"));
        assert_eq!(at(&d, name, "Rupees (20)"), Some(true));
        assert_eq!(at(&d, name, "Megaton Hammer"), crate::pot_slice::rules::at(&d, "KF Outside House of Twins Pot 1", "Megaton Hammer"));
        assert_eq!(at(&d, "KF Midos Top Left Chest", "Rupees (20)"), None);
        let m: BM<String, String> = [(name.to_string(), "Rupees (20)".to_string()), ("KF Midos Top Left Chest".to_string(), "Boomerang".to_string())].into_iter().collect();
        let s: SeedFile = SeedFile::new("s", &Settings::default(), "g", m).unwrap();
        let got: Vec<Item> = items(&d, &s, &BM::new()).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].loc.as_str(), got[0].actor.as_str()), (name, crate::pickup_pack::fall::dropped("Obj_Rupee_Red").as_str()));
    }
}
