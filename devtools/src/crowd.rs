use std::collections::BTreeSet as Set;

pub const MAX_KINDS: usize = 999;

pub const SPAWNS: &[(&str, &[&str])] = &[
    ("Enemy_Anubis", &["Enemy_Anubis_MagicField"]),
    ("Enemy_Bari", &["Enemy_Biri"]),
    ("Enemy_Beamos", &["BeamosBeam"]),
    ("Enemy_Beamos_For_High_Place", &["BeamosBeam"]),
    ("Enemy_Bubble_Green", &["Bubble_Green_Bullet_Aura"]),
    ("Enemy_DeadHand", &["Enemy_DeadHand_Hand"]),
    ("Enemy_Dekubaba", &["Enemy_Dekubaba_DekuStickDrop"]),
    ("Enemy_Dekubaba_Withered", &["Enemy_Dekubaba_DekuStickDrop", "Enemy_Dekubaba_Withered_DekuStickDrop"]),
    ("Enemy_Dodongo", &["Dodongo_Bullet_Fire", "Enemy_Dodongo_Attention"]),
    ("Enemy_FlockGuayManager", &["Enemy_Guay_Boss", "Enemy_Guay_Flock"]),
    ("Enemy_Floormaster", &["Enemy_Floormaster_Little"]),
    ("Enemy_Floormaster_Truth", &["Enemy_Floormaster_Little", "Enemy_Floormaster_Little_Truth"]),
    ("Enemy_Gohma_Egg", &["Enemy_Gohma_Larva"]),
    ("Enemy_Guay_Fixed", &["Enemy_Keese_Fire"]),
    ("Enemy_Keese", &["Enemy_Keese_Fire"]),
    ("Enemy_Keese_Ice", &["Enemy_Keese_Fire"]),
    ("Enemy_Keese_Truth", &["Enemy_Keese_Fire"]),
    ("Enemy_Leever_Big", &["Enemy_Leever"]),
    ("Enemy_MiddleBoss_BigOcto", &["Enemy_MiddleBoss_BigOcto_Attention", "Enemy_Shabom_BigOctoChild"]),
    ("Enemy_MiddleBoss_DarkLink", &["Enemy_MiddleBoss_DarkLink_EffectLocater"]),
    ("Enemy_MiddleBoss_FlareDancer", &["Enemy_MiddleBoss_FlareDancer_FireBody"]),
    ("Enemy_MiddleBoss_FlareDancer_FireBody", &["FlareDancer_Bullet_FireBall", "FlareDancer_Bullet_FireDanceBall"]),
    ("Enemy_MiddleBoss_Poe_Meg", &["Enemy_MiddleBoss_Poe_Meg_Dummy"]),
    ("Enemy_Moblin_Club", &["Enemy_MoblinClub_ShockWave"]),
    ("Enemy_Octorok", &["Octorok_Bullet"]),
    ("Enemy_Peahat", &["Enemy_Peahat_Larva"]),
    ("Enemy_Peahat_AircraftCarrier", &["Enemy_Peahat_Larva"]),
    ("Enemy_Poe_Big", &["Enemy_Poe"]),
    ("Enemy_Poe_Hyrule", &["PoeHyrule_Bullet_FireBall"]),
    ("Enemy_Scrub_Business", &["ScrubDeku_DekuNut"]),
    ("Enemy_Scrub_Deku", &["ScrubDeku_DekuNut"]),
    ("Enemy_Scrub_Deku_Brothers", &["ScrubDeku_DekuNut"]),
    ("Enemy_Scrub_Mad", &["ScrubDeku_DekuNut"]),
    ("Enemy_Tailpasaran", &["Enemy_Tailpasaran_Attention"]),
];

pub fn loads(k: &str) -> Vec<&str> {
    let mut out: Vec<&str> = vec![k];
    let mut n: usize = 0;
    while n < out.len() {
        let at: &str = out[n];
        let base: &str = ootrr_core::custom_enemies::origin(at);
        if let Some((_, kids)) = SPAWNS.iter().find(|x| x.0 == at || x.0 == base) {
            for c in kids.iter() {
                if !out.contains(c) {
                    out.push(c);
                }
            }
        }
        n += 1;
    }
    out
}

pub fn admits(seen: &Set<&str>, k: &str) -> bool {
    let mut after: Set<&str> = seen.clone();
    after.extend(loads(k));
    after.len() <= MAX_KINDS || after.len() <= seen.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_follows_spawns_transitively_and_admits_respects_cap() {
        assert!(loads("Enemy_Gohma_Egg").contains(&"Enemy_Gohma_Larva"));
        assert!(loads("Enemy_MiddleBoss_FlareDancer").contains(&"FlareDancer_Bullet_FireBall"));
        let names: Vec<String> = (0..MAX_KINDS).map(|i| format!("K{i}")).collect();
        let full: Set<&str> = names.iter().map(String::as_str).collect();
        assert!(admits(&full, "K0"));
        assert!(!admits(&full, "Enemy_Wolfos"));
    }
}
