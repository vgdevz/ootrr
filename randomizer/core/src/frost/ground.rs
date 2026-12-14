use crate::byml::Byml;
use crate::slice::data::Data;

pub fn name_for(fake: &str) -> String {
    format!("{fake}_Obj")
}

pub fn lift(d: &Data, info: &Byml, look: &str, actor: &str) -> f32 {
    let tier: Option<&str> = d.item(look).is_some_and(|i| !i.tiers.is_empty()).then_some(actor);
    crate::slice::key_spots::resolve(d, look, tier).ok().and_then(|p| crate::pickup_pack::lift::placed(info, &p.pack)).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "Small Key (Fire Temple)";

    #[test]
    fn an_ice_trap_that_looks_like_a_small_key_is_raised_like_a_placed_small_key() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let info: Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let d: Data = Data::load().unwrap();
        let actor: String = d.item(SMALL).and_then(|i| i.actor.clone()).unwrap();
        let got: f32 = lift(&d, &info, SMALL, &actor);
        assert!((got - 0.210).abs() <= 0.001, "the trap is raised by {got} and not 0.210");
    }
}
