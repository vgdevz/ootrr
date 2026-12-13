use crate::slice::data::{Data, State};
use crate::slice::place_rules::Spot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Carrier {
    Chest,
    StoryChest,
    Gift,
    Npc,
    Ground,
    Shop,
    Skull,
}

impl Carrier {
    pub const ALL: [Carrier; 7] = [Carrier::Chest, Carrier::StoryChest, Carrier::Gift, Carrier::Npc, Carrier::Ground, Carrier::Shop, Carrier::Skull];

    pub fn name(self) -> &'static str {
        match self {
            Carrier::Chest => "chest",
            Carrier::StoryChest => "story chest",
            Carrier::Gift => "NPC or scene gift",
            Carrier::Npc => "NPC with its own events",
            Carrier::Ground => "freestanding spot",
            Carrier::Shop => "shop deal",
            Carrier::Skull => "Gold Skulltula",
        }
    }
}

pub const TRADE: &str = "trade";

pub fn shown(c: Carrier) -> bool {
    matches!(c, Carrier::StoryChest | Carrier::Gift | Carrier::Npc)
}

pub fn lost(d: &Data, name: &str) -> bool {
    d.pots.has(name) || crate::pot_slice::targets::is_loc(d, name)
}

fn story_chest(d: &Data, name: &str) -> bool {
    let Some(l) = d.cat.by_name(name) else { return false };
    let chest: bool = l.kind == "chest" && !l.refs.is_empty() && (name == crate::slice::treasure::LOC || l.refs.iter().any(|r| d.events.keep.contains(&r.hash)));
    let ready: bool = matches!(d.state_of(name), Some(State::Eligible)) || (matches!(d.state_of(name), Some(State::Event)) && d.event_ok(name));
    chest && ready && d.flow.by_name(name).is_none() && !d.special(name) && !crate::slice::pickups::is_held(name) && !crate::shops::is_loc(name)
}

fn npc(d: &Data, name: &str) -> bool {
    crate::slice::chest_targets::is_sale(d, name) && d.flow_ok(name) && d.flow.by_name(name).is_some_and(|l| l.edits.iter().any(|e| e.role == "grant" || e.role == "offer"))
}

pub fn of(d: &Data, name: &str) -> Option<Carrier> {
    if lost(d, name) || crate::flow_extra::trade::is(name) || d.flow.by_name(name).is_some_and(|l| l.cat == TRADE) {
        None
    } else if crate::slice::skulls::is_skull(d, name) {
        Some(Carrier::Skull)
    } else if crate::shops::is_loc(name) {
        Some(Carrier::Shop)
    } else if crate::slice::silver::chest_ok(d, name) {
        Some(Carrier::Chest)
    } else if story_chest(d, name) {
        Some(Carrier::StoryChest)
    } else if crate::gift_keys::spot(d, name) && d.flow_ok(name) && crate::slice::chest_targets::is_sale(d, name) {
        Some(Carrier::Gift)
    } else if npc(d, name) {
        Some(Carrier::Npc)
    } else if d.cat.by_name(name).is_some_and(crate::slice::pickups::on_ground) {
        Some(Carrier::Ground)
    } else {
        None
    }
}

pub fn verdict(s: &Spot) -> Option<bool> {
    let enemy: bool = crate::enemy_souls::is_item(s.item);
    if enemy && !s.p.enemy_souls || !enemy && (!s.p.souls.on() || !crate::boss_souls::is_item(s.item)) {
        return None;
    }
    if !enemy && !crate::boss_souls::active(s.p.souls, s.item) || of(s.d, s.name).is_none() {
        return Some(false);
    }
    if crate::shops::is_loc(s.name) && (!s.p.shops.on() || !s.p.shops.deals()) {
        return Some(false);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as BM;

    use super::*;
    use crate::logic_items::ItemId;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::allowed;
    use crate::slice::logic::world_with;
    use crate::slice::support::{plan, Plan, Songs};
    use crate::world::{LocId, World};

    fn every_on() -> Settings {
        let mut s: Settings = Settings::default();
        crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        for (k, v) in [(crate::slice::skulls::SETTING, crate::slice::skulls::ALL), ("shuffle_shops", "deals_4"), ("shuffle_pots", "all"), ("shuffle_freestanding_items", "all")] {
            s.set(k, Value::s(v)).unwrap();
        }
        s
    }

    #[test]
    fn souls_go_to_every_credited_family_and_never_where_they_can_be_lost() {
        let d: Data = Data::load().unwrap();
        let s: Settings = every_on();
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let soul: ItemId = w.item("Queen Gohma Soul").unwrap();
        let ganon: ItemId = w.item("Ganondorf Soul").unwrap();
        let mut by: BM<Carrier, usize> = BM::new();
        let mut held: usize = 0;
        for l in 0..w.locs.len() {
            let name: &str = &w.locs[l].name;
            let ok: bool = allowed(&d, &w, &p, soul, l as LocId);
            if lost(&d, name) {
                held += 1;
                assert!(!ok, "{name} can lose a soul");
            }
            if ok {
                *by.entry(of(&d, name).unwrap()).or_default() += 1;
            }
            assert_eq!(allowed(&d, &w, &p, ganon, l as LocId), ok, "{name}");
        }
        for c in Carrier::ALL {
            assert!(by.get(&c).copied().unwrap_or(0) > 0, "no {} takes a soul", c.name());
        }
        assert!(held > 0);
        let mut off: Settings = s.clone();
        crate::boss_souls::set(&mut off, crate::boss_souls::Mode::Dungeons).unwrap();
        let po: Plan = plan(&off).unwrap();
        let wo: World = world_with(&d, &po.logic()).unwrap();
        let g: ItemId = wo.item("Ganondorf Soul").unwrap();
        assert!(!(0..wo.locs.len()).any(|l| allowed(&d, &wo, &po, g, l as LocId)), "Ganondorf's soul is placed only with the Ganon choice");
    }

    #[test]
    fn a_soul_is_never_a_song_at_a_song_lesson_or_at_a_trade_spot() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set(crate::boss_souls::SETTING, Value::s("dungeons")).unwrap();
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let it: ItemId = w.item("Morpha Soul").unwrap();
        let l: LocId = w.loc("Song from Saria").unwrap();
        assert_eq!(allowed(&d, &w, &p, it, l), p.songs == Songs::Anywhere && of(&d, "Song from Saria").is_some());
        assert_eq!(of(&d, "HC Malon Egg"), None);
        let n: usize = d.flow.locs.iter().filter(|l| l.cat == TRADE).inspect(|l| assert_eq!(of(&d, &l.name), None, "{}", l.name)).count();
        assert!(n > 0);
    }
}
