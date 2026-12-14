pub mod anubis;
pub mod beamos;
pub mod bubble;
pub mod darklink;
pub mod floormaster_mini;
pub mod gerudo;
pub mod knuckles;
pub mod leevers;
pub mod likelike_storage;
pub mod mad_scrub;
pub mod moblin_club;
pub mod moblin_spear;
pub mod pack;
pub mod poe;
pub mod tektites;
pub mod volvagia;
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
        .or_else(|| anubis::base_of(g))
        .or_else(|| bubble::base_of(g))
        .or_else(|| moblin_club::base_of(g))
        .or_else(|| moblin_spear::base_of(g))
        .or_else(|| poe::base_of(g))
        .or_else(|| wallmaster::base_of(g))
        .or_else(|| (g == beamos::CLASS).then_some(beamos::BASE))
}

pub fn origin(g: &str) -> &str {
    base_of(g).unwrap_or(g)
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
    pub wallmasters: Vec<&'static str>,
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
        wallmasters: wallmaster::placed(rf, late)?,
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
    extra += wallmaster::write(rf, pk, rst, &p.wallmasters)?;
    if encounters {
        extra += beamos::write(rf, pk, rst)?;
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
}
