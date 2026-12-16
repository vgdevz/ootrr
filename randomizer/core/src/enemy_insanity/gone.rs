use crate::enemy_rando::data::Placement as Pl;

pub const STEERED: &str = "not steered by its own logic group alone";
pub const WATER_STEERED: &str = "steered by the Lake Hylia Water Temple prefab logic group";

pub const GONE: [(&str, u64, &str); 18] = [
    ("Fire Temple Narrow Path Room Enemy 1", 0x460cfbb46eea7096, STEERED),
    ("Fire Temple Narrow Path Room Enemy 2", 0x9f0e0fef7795076f, STEERED),
    ("Fire Temple Narrow Path Room Enemy 3", 0x6c99489c06ac01b2, STEERED),
    ("Fire Temple Narrow Path Room Enemy 4", 0x183abc158edb3a84, STEERED),
    ("Fire Temple Narrow Path Room Enemy 5", 0xd83f3a9604aad4aa, STEERED),
    ("Fire Temple Narrow Path Room Enemy 6", 0x01c3318694586f9c, STEERED),
    ("Fire Temple Narrow Path Room Enemy 7", 0x033a297f54acf7ed, STEERED),
    ("Fire Temple Narrow Path Room Enemy 8", 0x34ca8b61e979579b, STEERED),
    ("Fire Temple Narrow Path Room Enemy 9", 0xdcbcfa1cf4cf712a, STEERED),
    ("Sacred Forest Meadow Enemy 1", 0xfd28f541e45d1407, STEERED),
    ("Sacred Forest Meadow Enemy 3", 0x10a52589516ead3b, STEERED),
    ("Sacred Forest Meadow Enemy 4", 0x382a1526c27a22a5, STEERED),
    ("Sacred Forest Meadow Enemy 5", 0xa1c69c80db0ff055, STEERED),
    ("Sacred Forest Meadow Enemy 6", 0x4cd1a6a866b41ca8, STEERED),
    ("Hideout 1 Torch Jail Enemy 1", 0xc3a2509caa6a291a, STEERED),
    ("Lake Hylia Enemy 4", 0xd5555b0a82d30da1, WATER_STEERED),
    ("Lake Hylia Enemy 5", 0xc88c12e00f433fa4, WATER_STEERED),
    ("Lake Hylia Enemy 6", 0x5dcd510b2d0237a3, WATER_STEERED),
];

pub fn reason(name: &str) -> Option<&'static str> {
    GONE.iter().find(|g| g.0 == name).map(|g| g.2)
}

pub fn reason_hash(h: u64) -> Option<&'static str> {
    GONE.iter().find(|g| g.1 == h).map(|g| g.2)
}

pub fn reason_of(p: &Pl) -> Option<&'static str> {
    p.drop.as_deref().and_then(reason).or_else(|| p.hash.and_then(reason_hash))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;

    use super::*;
    use crate::enemy_rando::data::{data, Data, Placement};

    #[test]
    fn the_listed_hashes_belong_to_the_listed_placements() {
        let d: &Data = data().unwrap();
        let mut seen: BS<u64> = BS::new();
        for (n, h, _) in GONE {
            assert!(seen.insert(h), "{n}");
            let hits: Vec<&Placement> = d.placements.iter().filter(|p| p.drop.as_deref() == Some(n)).collect();
            assert_eq!(hits.len(), 1, "{n}");
            assert_eq!(hits[0].hash, Some(h), "{n}");
        }
    }

    #[test]
    fn a_listed_name_has_its_reason_and_another_has_none() {
        assert_eq!(reason("Sacred Forest Meadow Enemy 1"), Some(STEERED));
        assert_eq!(reason("Sacred Forest Meadow Enemy 2"), None);
        assert_eq!(reason("Lake Hylia Enemy 4"), Some(WATER_STEERED));
        assert_eq!(reason_hash(0xd5555b0a82d30da1), Some(WATER_STEERED));
        assert_eq!(reason_hash(0), None);
    }
}
