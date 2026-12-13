use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::settings::seed::SeedFile;
use crate::settings::Loaded;
use crate::slice::data::Data;
use crate::slice::fill::vanilla_place;
use crate::slice::support::{plan, Plan};
use crate::start_reward::pick as pick_start;
use crate::world::{Placement, World};

pub fn add(d: &Data, p: &Plan, w: &mut World, seed: &str) -> Res<()> {
    if let Some((name, _)) = pick_start(seed, p.start.reward) {
        let i: ItemId = w.item(name).ok_or_else(|| E::Msg(format!("{name} is not in the logic item list")))?;
        w.start.push((i, 1));
    }
    for name in crate::slice::dungeon_items::start_items(d, p) {
        let i: ItemId = w.item(&name).ok_or_else(|| E::Msg(format!("{name} is not in the logic item list")))?;
        w.start.push((i, 1));
    }
    for (name, n) in p.kit.logic() {
        let i: ItemId = w.item(name).ok_or_else(|| E::Msg(format!("{name} is not in the logic item list")))?;
        w.start.push((i, n));
    }
    for name in &p.start.gear {
        let i: ItemId = w.item(name).ok_or_else(|| E::Msg(format!("{name} is not in the logic item list")))?;
        if !w.start.iter().any(|(id, _)| *id == i) {
            w.start.push((i, 1));
        }
    }
    if p.enemy_souls_mode.on() && p.starting_enemy_souls > 0 {
        for b in crate::enemy_souls::starting_souls_for(seed, p.enemy_souls_mode, p.starting_enemy_souls) {
            let i: ItemId = w.item(b.item).ok_or_else(|| E::Msg(format!("{} is not in the logic item list", b.item)))?;
            if !w.start.iter().any(|(id, _)| *id == i) {
                w.start.push((i, 1));
            }
        }
    }
    Ok(())
}

pub fn rebuild(d: &Data, seed: &SeedFile) -> Res<(World, Placement)> {
    let loaded: Loaded = seed.settings()?;
    let mut p: Plan = plan(&loaded.settings)?;
    let lay: Option<crate::shops::Layout> = crate::shops::seed::layout(seed)?;
    let owned: Option<Data> = lay.as_ref().map(|l| crate::shops::logic::data_with(d, l)).transpose()?;
    let d: &Data = owned.as_ref().unwrap_or(d);
    let foes: Vec<crate::enemy_rando::swap_plando::Entry> = crate::enemy_rando::swap_plando::parse_all(&seed.enemies)?;
    let mut w: World = crate::slice::generate::world_for(d, &p, lay.as_ref(), &seed.seed, &foes)?.0;
    if crate::slice::generate::settle_keys(d, &mut p, &w) {
        w = crate::slice::generate::world_for(d, &p, lay.as_ref(), &seed.seed, &foes)?.0;
    }
    add(d, &p, &mut w, &seed.seed)?;
    crate::entr::restore(&mut w, &seed.entrances)?;
    crate::boss_shuffle::restore(&mut w, &seed.entrances)?;
    crate::grotto_shuffle::restore(&mut w, &seed.entrances)?;
    crate::spawn::restore(&mut w, &seed.spawns)?;
    let mut place: Placement = vanilla_place(&w, d)?;
    if crate::start_items::pool::active(&p) {
        let mut named: Vec<String> = Vec::with_capacity(p.excluded.len());
        for e in &p.excluded {
            if let Ok(l) = crate::slice::plando::loc_of(&w, e) {
                named.push(w.locs[l].name.clone());
            }
        }
        p.excluded = named;
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(d, &w, &p);
        place = crate::start_items::pool::base(d, &w, &p, &place, &pk.free)?.0;
    }
    for (loc, item) in &seed.placements {
        let (Some(l), Some(i)) = (w.loc(loc), w.item(item)) else {
            continue;
        };
        place.put(l, i);
    }
    Ok((w, place))
}
