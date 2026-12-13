pub mod anubis;
pub mod beamos;
pub mod big_octo;
pub mod bubble;
pub mod darklink;
pub mod flare_dancer;
pub mod floormaster_mini;
pub mod gerudo;
pub mod guay;
pub mod knuckles;
pub mod leevers;
pub mod likelike_storage;
pub mod mad_scrub;
pub mod middle_boss_lizalfos;
pub mod moblin_club;
pub mod moblin_spear;
pub mod pack;
pub mod poe;
pub mod skull_kid;
pub mod stalchild;
pub mod tektites;
pub mod volvagia;
pub mod volvagia_die;
pub mod wallmaster;

use crate::byml::Node;
use crate::error::Res;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub fn base_of(g: &str) -> Option<&'static str> {
    knuckles::base_of(g)
        .or_else(|| gerudo::base_of(g))
        .or_else(|| darklink::base_of(g))
        .or_else(|| tektites::base_of(g))
        .or_else(|| leevers::base_of(g))
        .or_else(|| anubis::base_of(g))
        .or_else(|| big_octo::base_of(g))
        .or_else(|| flare_dancer::base_of(g))
        .or_else(|| middle_boss_lizalfos::base_of(g))
        .or_else(|| bubble::base_of(g))
        .or_else(|| moblin_club::base_of(g))
        .or_else(|| moblin_spear::base_of(g))
        .or_else(|| poe::base_of(g))
        .or_else(|| stalchild::base_of(g))
        .or_else(|| guay::base_of(g))
        .or_else(|| skull_kid::base_of(g))
        .or_else(|| wallmaster::base_of(g))
        .or_else(|| (g == beamos::CLASS).then_some(beamos::BASE))
        .or_else(|| (g == floormaster_mini::CLASS).then_some(floormaster_mini::BASE))
}

pub fn origin(g: &str) -> &str {
    base_of(g).unwrap_or(g)
}

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    out.extend(gerudo::sources());
    out.extend(darklink::sources());
    out.extend(volvagia::sources(&volvagia::SHAPE));
    for (base, _) in knuckles::PAIRS {
        out.push(pack::pack_of(base));
    }
    for (base, _) in tektites::PAIRS {
        out.push(pack::pack_of(base));
    }
    for (base, _) in stalchild::PAIRS {
        out.push(pack::pack_of(base));
    }
    for (base, _) in bubble::PAIRS {
        out.push(pack::pack_of(base));
    }
    for (base, _) in poe::PAIRS {
        out.push(pack::pack_of(base));
    }
    out.push(pack::pack_of(moblin_spear::BASE_KIND));
    out.push(pack::pack_of(moblin_club::BASE));
    out.push(pack::pack_of(anubis::BASE));
    out.push(pack::pack_of(big_octo::BASE));
    out.push(pack::pack_of(flare_dancer::BASE));
    out.push(pack::pack_of(middle_boss_lizalfos::BASE));
    out.push(pack::pack_of(wallmaster::BASE));
    out.push(pack::pack_of(beamos::BASE));
    out.push(beamos::MODEL_SRC.to_string());
    out.push(beamos::SHADER_NAMES.to_string());
    out.push(pack::pack_of(floormaster_mini::BASE));
    out.push(pack::pack_of(guay::FLOCK_BASE));
    out.push(pack::pack_of(guay::BOSS_BASE));
    out.push(pack::pack_of(skull_kid::BASE));
    out.push(skull_kid::DEATH_PROC.to_string());
    out.push(pack::pack_of(leevers::BASE));
    out.push(leevers::GLOBAL.to_string());
    out
}

pub fn names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = knuckles::copies();
    v.push(gerudo::CLASS);
    v.push(darklink::CLASS);
    v
}

pub fn shape(g: &str) -> Option<Vec<(String, Node)>> {
    if knuckles::base_of(g).is_some() {
        Some(knuckles::shape())
    } else if gerudo::base_of(g).is_some() {
        Some(gerudo::shape())
    } else {
        None
    }
}

pub struct Placed {
    pub tektites: Vec<&'static str>,
    pub knuckles: Vec<&'static str>,
    pub gerudos: Vec<&'static str>,
    pub darklinks: Vec<&'static str>,
    pub leevers: Vec<&'static str>,
    pub anubis: Vec<&'static str>,
    pub bubbles: Vec<&'static str>,
    pub moblin_clubs: Vec<&'static str>,
    pub moblin_spears: Vec<&'static str>,
    pub poes: Vec<&'static str>,
    pub stalchilds: Vec<&'static str>,
    pub wallmasters: Vec<&'static str>,
    pub guays: Vec<&'static str>,
    pub skull_kids: Vec<&'static str>,
    pub big_octos: Vec<&'static str>,
    pub flare_dancers: Vec<&'static str>,
    pub middle_boss_lizalfos: Vec<&'static str>,
    pub beamos: Vec<&'static str>,
    pub floormaster_minis: Vec<&'static str>,
}

pub fn scan_placed(rf: &mut Romfs, late: &[Out], giant: bool, swapped_leevers: bool) -> Res<Placed> {
    Ok(Placed {
        tektites: tektites::placed(rf, late)?,
        knuckles: knuckles::placed(rf, late)?,
        gerudos: gerudo::placed(rf, late)?,
        darklinks: darklink::placed(rf, late)?,
        leevers: leevers::classes_placed(rf, late, giant, swapped_leevers)?,
        anubis: anubis::placed(rf, late)?,
        bubbles: bubble::placed(rf, late)?,
        moblin_clubs: moblin_club::placed(rf, late)?,
        moblin_spears: moblin_spear::placed(rf, late)?,
        poes: poe::placed(rf, late)?,
        stalchilds: stalchild::placed(rf, late)?,
        wallmasters: wallmaster::placed(rf, late)?,
        guays: guay::placed(rf, late)?,
        skull_kids: skull_kid::placed(rf, late)?,
        big_octos: big_octo::placed(rf, late)?,
        flare_dancers: flare_dancer::placed(rf, late)?,
        middle_boss_lizalfos: middle_boss_lizalfos::placed(rf, late)?,
        beamos: beamos::placed(rf, late)?,
        floormaster_minis: floormaster_mini::placed(rf, late)?,
    })
}

pub fn write_placed(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, p: &Placed, encounters: bool) -> Res<usize> {
    let mut extra: usize = 0;
    extra += leevers::write(rf, pk, rst, &p.leevers)?;
    extra += tektites::write(rf, pk, rst, &tektites::classes(&p.tektites))?;
    extra += knuckles::write(rf, pk, rst, &p.knuckles)?;
    extra += gerudo::write(rf, pk, rst, &p.gerudos)?;
    extra += darklink::write(rf, pk, rst, &p.darklinks)?;
    extra += anubis::write(rf, pk, rst, &p.anubis)?;
    extra += bubble::write(rf, pk, rst, &p.bubbles)?;
    extra += moblin_club::write(rf, pk, rst, &p.moblin_clubs)?;
    extra += moblin_spear::write(rf, pk, rst, &p.moblin_spears)?;
    extra += poe::write(rf, pk, rst, &p.poes)?;
    extra += stalchild::write(rf, pk, rst, &p.stalchilds)?;
    extra += wallmaster::write(rf, pk, rst, &p.wallmasters)?;
    extra += guay::write(rf, pk, rst, &p.guays)?;
    extra += skull_kid::write(rf, pk, rst, &p.skull_kids)?;
    extra += big_octo::write(rf, pk, rst, &p.big_octos)?;
    extra += flare_dancer::write(rf, pk, rst, &p.flare_dancers)?;
    extra += middle_boss_lizalfos::write(rf, pk, rst, &p.middle_boss_lizalfos)?;
    if encounters || !p.beamos.is_empty() {
        extra += beamos::write(rf, pk, rst)?;
    }
    if encounters || !p.floormaster_minis.is_empty() {
        extra += floormaster_mini::write(rf, pk, rst)?;
    }
    Ok(extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_copy_kind_names_its_base_and_its_placement_keys() {
        let all: Vec<&str> = names();
        assert_eq!(all.len(), 5);
        for c in &all {
            let b: &str = base_of(c).unwrap();
            assert_eq!(origin(c), b);
            assert_eq!(origin(b), b);
            assert_eq!(shape(c).is_some_and(|s| !s.is_empty()), *c != darklink::CLASS, "{c}");
        }
        assert_eq!(origin(darklink::CLASS), darklink::BASE);
        assert_eq!(origin(gerudo::CLASS), gerudo::BASE);
        assert_eq!(shape(gerudo::CLASS), Some(gerudo::shape()));
        assert_eq!(shape("Enemy_Wolfos"), None);
    }

    #[test]
    fn no_custom_enemy_reads_an_environment_variable_outside_tests() {
        use std::fs;
        use std::path::{Path as P, PathBuf as PB};

        fn walk(dir: &P, out: &mut Vec<PB>) {
            for e in fs::read_dir(dir).unwrap() {
                let p: PB = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }

        let dir: PB = P::new(env!("CARGO_MANIFEST_DIR")).join("src/custom_enemies");
        let mut files: Vec<PB> = Vec::new();
        walk(&dir, &mut files);
        assert!(files.len() >= 20, "{}", files.len());
        let needle: String = ["env", "::var"].concat();
        for f in &files {
            let text: String = fs::read_to_string(f).unwrap();
            let shipped: &str = text.split("#[cfg(test)]").next().unwrap();
            assert!(!shipped.contains(&needle), "{} reads an environment variable outside its tests", f.display());
        }
    }
}
