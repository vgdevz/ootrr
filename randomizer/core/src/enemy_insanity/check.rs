use std::collections::BTreeSet as BS;

use crate::enemy_rando::data::{Data as Ed, Placement as Pl, Scope as Sc, Source as Sr};
use crate::enemy_insanity::apply::kept;
use crate::error::Res;

pub const FLAG_HEAD: &str = "RandoEnm.";
const WORD: &str = " Enemy ";

pub fn flag(h: u64) -> String {
    format!("{FLAG_HEAD}{h:016x}")
}

pub fn is_check(name: &str) -> bool {
    name.rsplit_once(WORD).is_some_and(|(a, n)| !a.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn flags_in(d: &Ed, name: &str) -> BS<String> {
    let found: Vec<&Pl> = d.placements.iter().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.drop.as_deref() == Some(name)).collect();
    kept(d, found).into_iter().filter_map(|p| p.hash).map(flag).collect()
}

pub fn flags(name: &str) -> Res<BS<String>> {
    Ok(flags_in(crate::enemy_rando::data::data()?, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::{data, Placement as Pl};

    #[test]
    fn a_check_name_ends_in_enemy_and_a_number_and_no_other_location_does() {
        for n in ["Hyrule Field Enemy 12", "Dodongos Cavern Lobby Enemy 3", "Test Enemy 1"] {
            assert!(is_check(n), "{n}");
        }
        for n in ["Enemy 1", " Enemy 1", "Hyrule Field Enemy", "Hyrule Field Enemy x", "Hyrule Field Enemy 1a", "HF Pot 3", "Kak 10 Gold Skulltula Reward", ""] {
            assert!(!is_check(n), "{n}");
        }
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut names: Vec<&str> = Vec::new();
        names.extend(d.flow.locs.iter().map(|l| l.name.as_str()));
        names.extend(d.cat.locs.iter().map(|l| l.name.as_str()));
        names.extend(d.scan.rows.iter().map(|r| r.name.as_str()));
        names.extend(d.pots.locs.iter().map(|l| l.name.as_str()));
        assert!(names.len() > 1000);
        let clash: Vec<&&str> = names.iter().filter(|n| is_check(n)).collect();
        assert!(clash.is_empty(), "{clash:?}");
        let named: Vec<&str> = data().unwrap().placements.iter().filter_map(|p| p.drop.as_deref()).collect();
        assert!(named.iter().all(|n| is_check(n)), "{named:?}");
    }

    #[test]
    fn the_flag_is_the_hash_in_sixteen_hex_digits_and_a_pair_gives_one_flag() {
        assert_eq!(flag(255), "RandoEnm.00000000000000ff");
        let base: Ed = crate::enemy_insanity::apply::tests::proven();
        let mut a: Pl = base.placements.iter().find(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.can_be_swapped && p.region.is_some() && p.hash.is_some() && p.room.is_none()).unwrap().clone();
        a.drop = Some("Test Enemy 7".to_string());
        a.hash = Some(0xabc);
        let mut b: Pl = a.clone();
        b.id = format!("{}/twin", a.id);
        let mut c: Pl = a.clone();
        c.id = format!("{}/other", a.id);
        c.hash = Some(0xdef);
        c.drop = Some("Test Enemy 8".to_string());
        let mut d: Ed = base;
        d.placements = vec![a, b, c];
        assert_eq!(flags_in(&d, "Test Enemy 7").into_iter().collect::<Vec<String>>(), vec!["RandoEnm.0000000000000abc".to_string()]);
        assert_eq!(flags_in(&d, "Test Enemy 8").into_iter().collect::<Vec<String>>(), vec!["RandoEnm.0000000000000def".to_string()]);
        assert!(flags_in(&d, "Test Enemy 9").is_empty());
        assert!(flags("Nowhere Enemy 1").unwrap().is_empty());
    }
}
