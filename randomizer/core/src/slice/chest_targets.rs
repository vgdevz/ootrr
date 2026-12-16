use std::collections::BTreeMap as BM;

use crate::dungeon_credit::{away, key_dungeon};
use crate::flow_locations::Choice;
use crate::error::{Error as E, Res};
use crate::pickup_persist::Extra;
use crate::progressive::{guarded, needs_every_holder};
use crate::settings::seed::SeedFile;
use crate::special;
use crate::slice::data::{Data, Ev, State};
use crate::slice::flow_pool::{dest_form, pool_actor};
use crate::slice::flow_wrap::wraps as flow_wraps;
use crate::slice::pickups as pu;
use crate::slice::support::plan;


#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub name: String,
    pub hash: u64,
    pub files: Vec<String>,
    pub old_item: String,
    pub new_item: String,
    pub old_actor: String,
    pub new_actor: String,
    pub ev: Option<Ev>,
    pub family: Option<&'static str>,
    pub key: Option<&'static str>,
    /// A boss heart whose item has no pickup this build can stand on the ground: its heart
    /// container turns into a chest (crate::boss_heart) instead of the item's pickup.
    pub heart_chest: bool,
}

fn tier_rank(d: &Data, item: &str, actor: &str) -> usize {
    d.item(item).and_then(|i| i.tiers.iter().position(|t| t == actor)).unwrap_or(usize::MAX)
}

fn vanilla_actor(d: &Data, loc: &str) -> Res<String> {
    if let Some(a) = crate::slice::skull_edit::vanilla_actor(d, loc) {
        return Ok(a);
    }
    if let Some(a) = pu::pool_actor(d, loc) {
        return Ok(a);
    }
    if is_sale(d, loc) {
        if let Some(a) = d.flow.by_name(loc).and_then(|l| l.item.clone()) {
            return Ok(pool_actor(d, loc, &a));
        }
    }
    if let Some(l) = d.cat.by_name(loc) {
        if l.item == crate::slice::trap_chests::ACTOR {
            let item: &str = d.pool_item(loc).ok_or_else(|| E::Msg(format!("{loc} has no vanilla item")))?;
            return d.item(item).and_then(|i| i.actor.clone()).ok_or_else(|| E::Msg(format!("{item} has no remake item actor")));
        }
        return Ok(l.item.clone());
    }
    d.flow
        .by_name(loc)
        .and_then(|l| l.item.clone())
        .ok_or_else(|| E::Msg(format!("{loc} is not in the catalog")))
}

/// The drop of an upgrade chain chest: the viewed tier, unless that tier sets off the chest
/// pre-grant (pregrant::clashes), then the first tier that does not.
pub fn view_drop(f: &str, view: Option<&str>) -> Res<&'static str> {
    let t: &[&'static str] = crate::progressive::tiers(f)?;
    if let Some(k) = view.and_then(|v| t.iter().position(|x| *x == v)) {
        if !crate::pregrant::clashes(f, k)? {
            return Ok(t[k]);
        }
    }
    crate::pregrant::chest_drop(f)
}

pub fn chest_drop(f: &str, view: Option<&str>) -> Res<String> {
    Ok(crate::ocarina_hold::chest_form(view_drop(f, view)?))
}

pub fn is_sale(d: &Data, loc: &str) -> bool {
    d.flow.by_name(loc).is_some() && d.cat.by_name(loc).is_none_or(|c| c.kind == "scrub" || (c.kind == "cow" && crate::flow_extra::cows::is(loc)))
}

pub(crate) fn adjust(d: &Data, item: &str, net: isize, acts: &mut Vec<String>) {
    if net > 0 {
        let canon: Option<String> = d.item(item).and_then(|i| i.actor.clone());
        for _ in 0..net {
            acts.extend(canon.clone());
        }
    } else if net < 0 {
        let cut: usize = acts.len().saturating_sub(net.unsigned_abs());
        acts.truncate(cut);
    }
}

pub(crate) fn actors_for(d: &Data, seed: &SeedFile) -> Res<BM<String, String>> {
    let mut pool: BM<String, Vec<String>> = BM::new();
    let mut dests: BM<String, Vec<String>> = BM::new();
    for (loc, item) in &seed.placements {
        if crate::pot_slice::targets::is_loc(d, loc) || crate::shops::seed::skip(loc) || crate::slice::silver::is_spot(loc) {
            continue;
        }
        let vanilla: &str = d.pool_item(loc).ok_or_else(|| E::Msg(format!("{loc} has no vanilla item")))?;
        let actor: String = match d.flow.by_name(loc).and_then(|l| l.item.clone()) {
            Some(a) if Some(vanilla) != d.vanilla_of(loc) => a,
            _ => vanilla_actor(d, loc)?,
        };
        pool.entry(vanilla.to_string()).or_default().push(actor);
        if !crate::slice::silver::is_item(item) && !crate::boss_souls::is_item(item) {
            dests.entry(item.clone()).or_default().push(loc.clone());
        }
    }
    let settings = seed.settings()?.settings;
    let pl: crate::slice::support::Plan = plan(&settings)?;
    let stripped: bool = crate::start_items::pool::active(&pl);
    let hunt: bool = pl.triforce.is_some();
    let hearts_changed: bool = settings.int("starting_hearts")? != crate::start_items::give::VANILLA_HEARTS;
    let mut out: BM<String, String> = BM::new();
    for (item, locs) in &dests {
        let mut acts: Vec<String> = pool.get(item).cloned().unwrap_or_default();
        let net: isize = crate::pot_slice::targets::delta(d, seed, item) + crate::shops::seed::delta(seed, item) + crate::slice::silver::delta(seed, item) + seed.copies.get(item).copied().unwrap_or(0) as isize;
        if acts.is_empty()
            && let Some(a) = crate::ap::item::foreign_actor(d, item)
        {
            acts = vec![a; locs.len()];
        }
        adjust(d, item, net, &mut acts);
        if stripped || hunt || (hearts_changed && crate::start_items::pool::heart_adjusted_item(item)) {
            crate::start_items::pool::fit_actors(d, item, locs.len(), &mut acts);
        }
        if pl.rewards.trade {
            crate::open_world::trade_shuffle::fit_actors(d, item, locs.len(), &mut acts);
        }
        crate::bombchu_bag::pool::fit_actors(item, locs.len(), &mut acts);
        crate::green_rupees::fit_actors(d, item, locs.len(), &mut acts);
        if pl.open.zora {
            crate::open_world::ruto_bottle::fit_actors(d, item, locs.len(), &mut acts);
        }
        crate::child_wallet::fit_actors(d, pl.child_wallet, item, locs.len(), &mut acts);
        if pl.souls.on() || pl.enemy_souls {
            crate::boss_souls::pool::fit_actors(d, item, locs.len(), &mut acts);
        }
        if hunt && item == crate::triforce::ITEM {
            while acts.len() < locs.len() {
                acts.push(crate::triforce::CARRIER.to_string());
            }
        }
        if crate::slice::data::loose() && acts.len() != locs.len() {
            adjust(d, item, locs.len() as isize - acts.len() as isize, &mut acts);
        }
        if acts.len() != locs.len() {
            return Err(E::Msg(format!(
                "the seed places {} copies of {item} but its chests hold {}, this seed does not belong to these game files",
                locs.len(),
                acts.len()
            )));
        }
        acts.sort_by(|x, y| (tier_rank(d, item, x), x).cmp(&(tier_rank(d, item, y), y)));
        for (loc, actor) in locs.iter().zip(acts) {
            out.insert(loc.clone(), dest_form(d, item, loc, actor));
        }
    }
    for (loc, item) in &seed.placements {
        if let Some(b) = crate::boss_souls::of_item(item).filter(|_| crate::boss_souls::carrier::of(d, loc).is_some_and(crate::boss_souls::tbox::shows)) {
            out.insert(loc.clone(), crate::boss_souls::tbox::content(b.tag));
        }
    }
    Ok(out)
}

/// The targets of a seed as the build sees them once slice::seed_packs has written the
/// pickup packs its freestanding spots need (Pieces of Heart on the ground are always shuffled,
/// so most seeds need some).
#[cfg(test)]
pub(crate) fn targets(d: &Data, seed: &SeedFile) -> Res<(Vec<Target>, usize, Vec<Choice>)> {
    let v: crate::slice::tier_order::Verdict = crate::slice::tier_order::fixed_actors(d, seed)?;
    let mut extra: Extra = Extra::default();
    for w in crate::slice::seed_packs::need(d, seed, &v.assign)?.into_values() {
        extra.packs.insert(w.name, Vec::new());
    }
    targets_with(d, seed, false, &v.assign, &extra)
}

pub(crate) fn targets_with(d: &Data, seed: &SeedFile, roam: bool, fixed: &BM<String, String>, extra: &Extra) -> Res<(Vec<Target>, usize, Vec<Choice>)> {
    let mut out: Vec<Target> = Vec::new();
    let mut flows: Vec<Choice> = Vec::new();
    let mut same: usize = 0;
    let given: BM<String, String> = actors_for(d, seed)?;
    let bag: crate::bombchu_bag::Bag = crate::bombchu_bag::of(seed);
    let views: BM<String, String> = crate::slice::tier_order::chest_views(d, seed)?;
    let wrapped: BM<String, &'static str> = flow_wraps(d, seed);
    for (loc, item) in &seed.placements {
        if crate::pot_slice::targets::is_loc(d, loc) || crate::slice::skulls::is_skull(d, loc) || crate::shops::seed::skip(loc) || crate::slice::silver::is_item(item) {
            continue;
        }
        if let Some(t) = crate::slice::silver::targets(loc, item)? {
            out.extend(t);
            continue;
        }
        if loc == crate::slice::tcg_keys::SALESMAN && crate::slice::tcg_keys::active(d) {
            continue;
        }
        if is_sale(d, loc) {
            if !d.flow_ok(loc) && !d.song_ok(loc) {
                return Err(E::Msg(format!("{loc} cannot be placed, its reward event is not supported")));
            }
            if crate::scrubs_a::home(d, loc, item) {
                same += 1;
                continue;
            }
            if wrapped.contains_key(loc) {
                continue;
            }
            // A priced sale's upgrade is the tier the reach order fixed (tier_order); a hold up
            // cannot show an Ocarina tier, so it sells its pickup actor (crate::ocarina_hold).
            let actor: String = match fixed.get(loc) {
                Some(a) => crate::ocarina_hold::shown_at(d, loc, a).unwrap_or_else(|| a.clone()),
                None => given.get(loc).cloned().ok_or_else(|| E::Msg(format!("{loc} was given no item actor")))?,
            };
            if !crate::flow_extra::cows::is(loc) && Some(actor.as_str()) == d.flow.by_name(loc).and_then(|l| l.item.as_deref()) {
                same += 1;
            } else {
                flows.push(Choice { location: loc.clone(), item: actor });
            }
            continue;
        }
        if let Some(l) = d.cat.by_name(loc).filter(|l| pu::is_world(l)) {
            let t: Vec<Target> = pu::targets_with(d, l, item, extra, fixed.get(loc).map(|a| a.as_str()))?;
            if t.is_empty() {
                same += 1;
            } else {
                out.extend(t);
            }
            continue;
        }
        if let Some(l) = d.cat.by_name(loc).filter(|l| l.kind == "bossheart") {
            // The item stands where the heart container would appear, as the freestanding spots
            // do. Only an item with no ground pickup and no seed pack falls back to a chest.
            if let Ok(t) = pu::targets_with(d, l, item, extra, fixed.get(loc).map(|a| a.as_str())) {
                if t.is_empty() {
                    same += 1;
                } else {
                    out.extend(t);
                }
                continue;
            }
            let new: &crate::slice::data::Item = d.item(item).ok_or_else(|| E::Msg(format!("unknown item {item}")))?;
            if new.actor.is_none() {
                return Err(E::Msg(format!("{item} has no remake item actor and cannot be placed")));
            }
            let new_actor: String = fixed.get(loc).or_else(|| given.get(loc)).cloned().ok_or_else(|| E::Msg(format!("{loc} was given no item actor")))?;
            if new_actor == l.item {
                same += 1;
                continue;
            }
            let vanilla: &str = d.vanilla_of(loc).ok_or_else(|| E::Msg(format!("{loc} has no vanilla item")))?;
            // A small key in the boss heart's chest is credited to its dungeon like any chest key.
            let key: Option<&'static str> = if new.kind == "SmallKey" {
                let name: &str = new.dungeon.as_deref().unwrap_or("");
                let k: &'static str = key_dungeon(name).ok_or_else(|| E::Msg(format!("{item} cannot be placed in a chest, no key count belongs to it")))?;
                (roam || away(d, loc, k)).then_some(k)
            } else {
                None
            };
            for r in &l.refs {
                out.push(Target {
                    name: loc.clone(),
                    hash: r.hash,
                    files: r.files.clone(),
                    old_item: vanilla.to_string(),
                    new_item: item.clone(),
                    old_actor: l.item.clone(),
                    new_actor: new_actor.clone(),
                    ev: None,
                    family: None,
                    key,
                    heart_chest: true,
                });
            }
            continue;
        }
        match d.state_of(loc) {
            Some(State::Eligible) => {}
            Some(State::Event) if d.event_ok(loc) => {}
            None if pu::is_held(loc) => {}
            Some(s) => {
                return Err(E::Msg(format!("{loc} cannot be placed, it stays vanilla because {}", s.why())));
            }
            None => return Err(E::Msg(format!("{loc} is not a chest this build knows"))),
        }
        let vanilla: &str = d.vanilla_of(loc).ok_or_else(|| E::Msg(format!("{loc} has no vanilla item")))?;
        let new: &crate::slice::data::Item = d.item(item).ok_or_else(|| E::Msg(format!("unknown item {item}")))?;
        if new.actor.is_none() && !crate::boss_souls::is_item(item) && item != crate::triforce::ITEM {
            return Err(E::Msg(format!("{item} has no remake item actor and cannot be placed")));
        }
        let family: Option<&'static str> = d
            .family(item)
            .filter(|f| !needs_every_holder(f) || d.holders(f).iter().all(|h| seed.placements.contains_key(*h) || d.wrappable(h)))
            .filter(|_| loc != crate::slice::treasure::LOC);
        let new_actor: String = match family {
            // The chest raises its drop actor, so it holds the tier the player most likely gets
            // there (tier_order::chest_views); the chain grants the right tier either way.
            Some(f) => chest_drop(f, views.get(loc.as_str()).map(|s| s.as_str()))?,
            None => fixed.get(loc).or_else(|| given.get(loc)).cloned().ok_or_else(|| E::Msg(format!("{loc} was given no item actor")))?,
        };
        // A story chest or the Treasure Chest Game prize keeps its event; its key is credited
        // after it (crate::dungeon_credit::gets::stage_credit_chests).
        let story: bool = loc == crate::slice::treasure::LOC || d.cat.by_name(loc).is_some_and(|l| l.refs.iter().any(|r| d.events.keep.contains(&r.hash)));
        let key: Option<&'static str> = if new.kind == "SmallKey" && !story {
            let name: &str = new.dungeon.as_deref().unwrap_or("");
            let k: &'static str = key_dungeon(name).ok_or_else(|| E::Msg(format!("{item} cannot be placed in a chest, no key count belongs to it")))?;
            (roam || away(d, loc, k)).then_some(k)
        } else {
            None
        };
        let l: &crate::catalog::Loc = d.cat.by_name(loc).ok_or_else(|| E::Msg(format!("{loc} is not in the catalog")))?;
        // A bomb item in a chest that already held bombs still needs the bomb bag guard, or the
        // vanilla get event hands out a usable bomb bag along with the bombs.
        let room: bool = crate::slice::tcg_keys::is_room(loc) && crate::slice::tcg_keys::active(d);
        if family.is_none() && key.is_none() && new_actor == l.item && !guarded(&new_actor, bag) && !room {
            same += 1;
            continue;
        }
        for r in &l.refs {
            out.push(Target {
                name: loc.clone(),
                hash: r.hash,
                files: r.files.clone(),
                old_item: vanilla.to_string(),
                new_item: item.clone(),
                old_actor: l.item.clone(),
                new_actor: new_actor.clone(),
                ev: d.event_mode(r.hash),
                family,
                key,
                heart_chest: false,
            });
        }
    }
    out.extend(unshuffled_bomb_chests(d, seed, bag));
    if bag.on() {
        out.extend(unshuffled_bag_home(d, seed));
    }
    Ok((out, same, flows))
}

fn unshuffled_bag_home(d: &Data, seed: &SeedFile) -> Vec<Target> {
    let home: &str = crate::bombchu_bag::pool::HOME;
    let Some(l) = d.cat.by_name(home).filter(|_| !seed.placements.contains_key(home) && d.state_of(home) == Some(State::Eligible)) else {
        return Vec::new();
    };
    l.refs
        .iter()
        .map(|r| Target {
            name: l.name.clone(),
            hash: r.hash,
            files: r.files.clone(),
            old_item: crate::bombchu_bag::ITEM.to_string(),
            new_item: crate::bombchu_bag::ITEM.to_string(),
            old_actor: l.item.clone(),
            new_actor: crate::bombchu_bag::ACTOR.to_string(),
            ev: d.event_mode(r.hash),
            family: None,
            key: None,
            heart_chest: false,
        })
        .collect()
}

/// Chests that keep their vanilla bombs because this seed does not shuffle them. Opened before
/// the bomb bag is found, their vanilla get event would hand out a usable bag with the bombs, so
/// they take the same bomb bag guard as a shuffled bomb chest.
fn unshuffled_bomb_chests(d: &Data, seed: &SeedFile, bag: crate::bombchu_bag::Bag) -> Vec<Target> {
    let mut out: Vec<Target> = Vec::new();
    for l in d.cat.locs.iter().filter(|l| l.kind == "chest" && guarded(&l.item, bag) && !seed.placements.contains_key(&l.name)) {
        if d.state_of(&l.name) != Some(State::Eligible) || d.keeps_event(&l.name) || special::sized(l.refs.first().map(|r| r.hash).unwrap_or(0)).is_some() {
            continue;
        }
        let vanilla: String = d.vanilla_of(&l.name).unwrap_or(&l.vanilla).to_string();
        for r in &l.refs {
            out.push(Target {
                name: l.name.clone(),
                hash: r.hash,
                files: r.files.clone(),
                old_item: vanilla.clone(),
                new_item: vanilla.clone(),
                old_actor: l.item.clone(),
                new_actor: l.item.clone(),
                ev: d.event_mode(r.hash),
                family: None,
                key: None,
                heart_chest: false,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::slice::generate::generate;

    const DEALS_AND_POTS: &str = "OOTRR1-BEAQGCQBAMGACAQOAEDA6AIGCAAQOEQBAYRQCBBGAEASQAICFEAQCNABAE5ACASHAEAUQAIBJQAQCTYBAJIAUCIAAEBAGBAFAYDQQYABAHFOQ";

    #[test]
    fn shop_deals_give_back_the_copies_pots_took_before_the_chest_count_is_cut() {
        let d: Data = Data::load().unwrap();
        let s: Settings = Settings::decode(DEALS_AND_POTS).unwrap().settings;
        let item: &str = "Bombs (20)";
        // Whether a chest draws the item is up to the seed, so look at a few of them.
        let mut placed: usize = 0;
        for n in 12..24 {
            let g = generate(&s, &format!("auditb{n}")).unwrap();
            let f: &SeedFile = &g.seed_file;
            // Seed luck: only seeds where the pots took a copy and a shop deal gives one back count.
            if crate::pot_slice::targets::delta(&d, f, item) >= 0 || crate::shops::seed::delta(f, item) <= 0 {
                continue;
            }
            let given: BM<String, String> = actors_for(&d, f).unwrap();
            placed += given.keys().filter(|l| f.placements.get(*l).is_some_and(|i| i == item)).count();
            if placed > 0 {
                break;
            }
        }
        assert!(placed > 0);
    }

    /// A tester's settings with three excluded checks (the two Deku Theater masks and the Lost
    /// Woods Ocarina game): the excluded spots used to roll a new junk item after the fill, so
    /// the seed held one Rupees (5), Deku Nuts (5) or Deku Sticks (3) more than its chests.
    const EXCLUDED: &str = "OOTRR1-AMAQABABAAGUWAY2IRSWW5JAKRUGKYLUMVZCATLBONVSA33GEBKHE5LUNALUIZLLOUQFI2DFMF2GK4RAKNVXK3DMEBGWC43LCZGFOICPMNQXE2LOMEQE2ZLNN5ZHSICHMFWWKEABAESAGAQZDUSQIAYDBAFSMAIBE4AQCKABAEUQCAJKAEAS2AIBGMAQCNABAI3ACAKBAEAUMAICI4AQCSABAFEQCAKLAEAUYAIBJYAQETYBAJIAUCIAAEBAGBAFAYDQQUQBAFJQCAKVAEAV2AIBLYAQCYABAFQQCA3EAEAWSAIANUAQE3QCVQBG6AVAAZYQCAMHAEAQBCABAEAY2AIBAGKQCAIBTEAQCANDAEAQDJABAEAVDHA";

    #[test]
    fn excluded_checks_keep_the_chest_counts() {
        let d: Data = Data::load().unwrap();
        let s: Settings = Settings::decode(EXCLUDED).unwrap().settings;
        for name in ["88dghfbnedg9", "p1", "p2", "p3", "p4", "p5"] {
            let g = generate(&s, name).unwrap();
            let f: &SeedFile = &g.seed_file;
            actors_for(&d, f).unwrap_or_else(|e| panic!("{name}: {e}"));
            for loc in ["Deku Theater Mask of Truth", "Deku Theater Skull Mask", "LW Ocarina Memory Game"] {
                let item: &String = f.placements.get(loc).unwrap();
                assert!(crate::slice::place_rules::junk(&d, item), "{name}: {loc} holds {item}");
            }
        }
    }

    const MIRROR: &str = "Spirit Temple Mirror Shield Chest";
    const SILVER: &str = "Spirit Temple Silver Gauntlets Chest";

    #[test]
    fn an_own_dungeon_key_in_a_spirit_hand_chest_names_its_dungeon_and_the_temple_chests_do_not() {
        let d: Data = Data::load().unwrap();
        let g = generate(&Settings::default(), "hand keys").unwrap();
        let mut f: SeedFile = g.seed_file.clone();
        let key: &str = "Small Key (Spirit Temple)";
        let homes: Vec<String> = f
            .placements
            .iter()
            .filter(|(l, i)| *i == key && d.cat.by_name(l).is_some_and(|c| c.kind == "chest") && !crate::dungeon_credit::away(&d, l, "SpiritTemple"))
            .map(|(l, _)| l.clone())
            .collect();
        assert!(homes.len() >= 3, "{homes:?}");
        assert!(crate::dungeon_credit::away_dungeons(&d, &f).is_empty());
        for (hand, home) in [MIRROR, SILVER].iter().zip(&homes) {
            let was: String = f.placements.get(*hand).cloned().unwrap();
            f.placements.insert(hand.to_string(), key.to_string());
            f.placements.insert(home.clone(), was);
        }
        assert!(crate::dungeon_credit::away(&d, SILVER, "SpiritTemple"));
        assert_eq!(crate::dungeon_credit::away_dungeons(&d, &f), vec!["SpiritTemple"]);
        let fixed: BM<String, String> = crate::slice::tier_order::fixed_actors(&d, &f).unwrap().assign;
        let mut extra: Extra = Extra::default();
        for w in crate::slice::seed_packs::need(&d, &f, &fixed).unwrap().into_values() {
            extra.packs.insert(w.name, Vec::new());
        }
        let (ts, _, _) = targets_with(&d, &f, false, &fixed, &extra).unwrap();
        let mirror: Vec<&Target> = ts.iter().filter(|t| t.name == MIRROR).collect();
        assert!(!mirror.is_empty() && mirror.iter().all(|t| t.key == Some("SpiritTemple")), "{mirror:?}");
        let left: &String = &homes[2];
        assert!(ts.iter().filter(|t| t.name == *left).all(|t| t.key.is_none()), "{left}");
        let (roamed, _, _) = targets_with(&d, &f, true, &fixed, &extra).unwrap();
        assert!(roamed.iter().filter(|t| t.name == *left).all(|t| t.key == Some("SpiritTemple")), "{left}");
    }

    #[test]
    fn the_net_count_is_applied_once() {
        let d: Data = Data::load().unwrap();
        let canon: String = d.item("Bombs (20)").and_then(|i| i.actor.clone()).unwrap();
        let mut acts: Vec<String> = vec!["a".to_string()];
        adjust(&d, "Bombs (20)", -4 + 5, &mut acts);
        assert_eq!(acts, vec!["a".to_string(), canon.clone()]);
        adjust(&d, "Bombs (20)", -3, &mut acts);
        assert!(acts.is_empty());
        adjust(&d, "Bombs (20)", 0, &mut acts);
        assert!(acts.is_empty());
    }
}
