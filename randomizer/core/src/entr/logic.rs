use std::collections::HashMap as HM;

use crate::entr::blue_warp::{region, BOSSES, WARPS};
use crate::entr::data::{load, Cat};
use crate::entr::layout::{ages_fit, Layout};
use crate::entr::mode::Mode;
use crate::entr::pools::{find, DUNGEONS};
use crate::error::{Error as E, Res};
use crate::rng::Rng;
use crate::search::Search;
use crate::logic_items::ItemId;
use crate::world::{ExitId, LocId, Placement, RegionId, World};

pub const STEPS: u32 = 600;

#[derive(Debug, Clone)]
pub struct Wires {
    pub entry: Vec<ExitId>,
    pub exit: Vec<ExitId>,
    pub inner: Vec<RegionId>,
    pub outer: Vec<RegionId>,
    pub warp: Vec<(usize, ExitId)>,
    pub land: Vec<RegionId>,
}

fn exit_of(ix: &HM<String, ExitId>, from: &str, to: &str) -> Res<ExitId> {
    ix.get(&format!("{from} -> {to}")).copied().ok_or_else(|| E::Msg(format!("the logic has no exit {from} -> {to}")))
}

pub fn wires(w: &World) -> Res<Wires> {
    let ix: HM<String, ExitId> = w.exits.iter().enumerate().map(|(i, x)| (x.name.clone(), i)).collect();
    let mut out: Wires = Wires { entry: Vec::new(), exit: Vec::new(), inner: Vec::new(), outer: Vec::new(), warp: Vec::new(), land: Vec::new() };
    for (spot, c) in DUNGEONS.iter().enumerate() {
        let r: &str = region(spot)?;
        out.land.push(w.region(r).ok_or_else(|| E::Msg(format!("the logic has no region {r}")))?);
        out.entry.push(exit_of(&ix, c.entry.0, c.entry.1)?);
        out.exit.push(exit_of(&ix, c.exit.0, c.exit.1)?);
        out.inner.push(w.region(c.entry.1).ok_or_else(|| E::Msg(format!("the logic has no region {}", c.entry.1)))?);
        out.outer.push(w.region(c.exit.1).ok_or_else(|| E::Msg(format!("the logic has no region {}", c.exit.1)))?);
    }
    for (boss, from) in BOSSES.iter().zip(WARPS) {
        let d: usize = find(boss).ok_or(E::Format("a boss dungeon is not in the pool"))?;
        let own: &str = region(d)?;
        out.warp.push((d, exit_of(&ix, from, own)?));
    }
    Ok(out)
}

pub fn wire(w: &mut World, x: &Wires, l: &Layout) {
    for (spot, d) in l.at.iter().enumerate() {
        w.exits[x.entry[spot]].to = x.inner[*d];
        w.exits[x.exit[*d]].to = x.outer[spot];
    }
    for (d, e) in &x.warp {
        w.exits[*e].to = x.land[l.spot_of(*d)];
    }
}

pub fn apply(w: &mut World, l: &Layout) -> Res<()> {
    l.check()?;
    let x: Wires = wires(w)?;
    wire(w, &x, l);
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Have {
    pub fixed: Placement,
    pub prog: Vec<ItemId>,
    pub keys: Vec<(ItemId, String)>,
    pub free: Vec<LocId>,
}

fn key_home(w: &World, name: &str) -> Option<String> {
    let rest: &str = name.strip_prefix("Boss Key (").or_else(|| name.strip_prefix("Small Key ("))?;
    let home: &str = rest.strip_suffix(')')?;
    w.regions.iter().any(|r| r.dungeon.as_deref() == Some(home)).then(|| home.to_string())
}

pub fn have(w: &World, vanilla: &Placement, free: &[LocId]) -> Have {
    let mut fixed: Placement = vanilla.clone();
    let mut prog: Vec<ItemId> = Vec::new();
    for l in free {
        if let Some(i) = fixed.get(*l)
            && w.items.adv[i]
        {
            prog.push(i);
        }
        fixed.item[*l] = None;
    }
    let mut keys: Vec<(ItemId, String)> = Vec::new();
    for i in &prog {
        if let Some(d) = key_home(w, &w.items.names[*i])
            && !keys.iter().any(|k| k.0 == *i)
        {
            keys.push((*i, d));
        }
    }
    Have { fixed, prog, keys, free: free.to_vec() }
}

pub fn reach(w: &World, h: &Have) -> (bool, Vec<bool>) {
    let mut s: Search = Search::new(w);
    s.settle(&h.fixed, true);
    s.add_all(&h.prog);
    s.settle(&h.fixed, true);
    let got: Vec<bool> = w.real.iter().map(|l| s.loc_access(*l)).collect();
    (s.won(), got)
}

pub fn keeps(base: &[bool], got: &[bool]) -> bool {
    base.iter().zip(got.iter()).all(|(b, g)| !*b || *g)
}

pub fn keys_fit(w: &World, h: &Have) -> bool {
    for (k, home) in &h.keys {
        let mut prog: Vec<ItemId> = h.prog.clone();
        if let Some(at) = prog.iter().position(|x| x == k) {
            prog.swap_remove(at);
        }
        let mut s: Search = Search::new(w);
        s.settle(&h.fixed, true);
        s.add_all(&prog);
        s.settle(&h.fixed, true);
        let open: bool = h.free.iter().any(|l| w.regions[w.locs[*l].region].dungeon.as_deref() == Some(home.as_str()) && s.loc_access(*l));
        if !open {
            return false;
        }
    }
    true
}

pub fn pick(w: &mut World, m: Mode, seed: &str, h: &Have) -> Res<Layout> {
    if m != Mode::Dungeons {
        return Err(E::Msg(format!("entrance mode {} has no pool in this build", m.id())));
    }
    let cat: Cat = load()?;
    let x: Wires = wires(w)?;
    let (won, base): (bool, Vec<bool>) = reach(w, h);
    if !won {
        return Err(E::Format("the logic cannot reach the goal with the shuffled items even before the entrances move"));
    }
    let mut r: Rng = Rng::from_text(&format!("{seed}/entrances"));
    let n: u64 = DUNGEONS.len() as u64;
    let mut cur: Layout = Layout::vanilla();
    let mut tried: HM<Vec<usize>, bool> = HM::new();
    for _ in 0..STEPS {
        let i: usize = r.below(n) as usize;
        let k: usize = r.below(n - 1) as usize;
        let j: usize = if k >= i { k + 1 } else { k };
        let mut next: Layout = cur.clone();
        next.at.swap(i, j);
        let good: bool = match tried.get(&next.at) {
            Some(g) => *g,
            None => {
                let g: bool = ages_fit(&cat, &next)?.is_empty() && {
                    wire(w, &x, &next);
                    let (ok, got): (bool, Vec<bool>) = reach(w, h);
                    ok && keeps(&base, &got) && keys_fit(w, h)
                };
                tried.insert(next.at.clone(), g);
                g
            }
        };
        if good {
            cur = next;
        }
    }
    wire(w, &x, &cur);
    if cur.moved() == 0 {
        return Err(E::Msg(format!("no dungeon entrance could move in {STEPS} tries under these settings, try another seed text")));
    }
    Ok(cur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::data::Data;
    use crate::slice::fill::vanilla_place;
    use crate::slice::logic::world;

    fn all(d: &Data, w: &World) -> Have {
        let p: crate::slice::support::Plan = crate::slice::support::plan(&crate::settings::Settings::default()).unwrap();
        let pk: crate::slice::pick::Pick = crate::slice::pick::pick(d, w, &p);
        have(w, &vanilla_place(w, d).unwrap(), &pk.free)
    }

    #[test]
    fn wiring_moves_both_directions_and_vanilla_puts_them_back() {
        let d: Data = Data::load().unwrap();
        let mut w: World = world(&d).unwrap();
        let x: Wires = wires(&w).unwrap();
        let deku: usize = find("Deku Tree").unwrap();
        let fire: usize = find("Fire Temple").unwrap();
        let mut l: Layout = Layout::vanilla();
        l.at.swap(deku, fire);
        wire(&mut w, &x, &l);
        assert_eq!(w.regions[w.exits[x.entry[deku]].to].name, "Fire Temple Lower");
        assert_eq!(w.regions[w.exits[x.exit[fire]].to].name, "KF Outside Deku Tree");
        assert_eq!(w.regions[w.exits[x.entry[fire]].to].name, "Deku Tree Lobby");
        assert_eq!(w.regions[w.exits[x.exit[deku]].to].name, "DMC Fire Temple Entrance");
        wire(&mut w, &x, &Layout::vanilla());
        assert_eq!(w.regions[w.exits[x.entry[deku]].to].name, "Deku Tree Lobby");
        assert_eq!(w.regions[w.exits[x.exit[fire]].to].name, "DMC Fire Temple Entrance");
    }

    fn lands(w: &World, warp: &str) -> String {
        let at: usize = w.exits.iter().position(|e| e.name.starts_with(&format!("{warp} -> "))).unwrap();
        w.regions[w.exits[at].to].name.clone()
    }

    #[test]
    fn a_blue_warp_leads_outside_the_door_its_dungeon_sits_behind() {
        let d: Data = Data::load().unwrap();
        let mut w: World = world(&d).unwrap();
        let fresh: Vec<RegionId> = w.exits.iter().map(|e| e.to).collect();
        let at: [&str; 11] = [
            "KF Outside Deku Tree",
            "Death Mountain",
            "Zoras Fountain",
            "Kakariko Village",
            "Sacred Forest Meadow",
            "DMC Central Local",
            "Lake Hylia",
            "Graveyard Warp Pad Region",
            "Desert Colossus",
            "ZF Ice Ledge",
            "Gerudo Fortress",
        ];
        let (mut wrong, mut n): (Vec<String>, usize) = (Vec::new(), 0);
        for (b, boss) in BOSSES.iter().enumerate() {
            for (spot, want) in at.iter().enumerate() {
                let mut l: Layout = Layout::vanilla();
                l.at.swap(spot, find(boss).unwrap());
                apply(&mut w, &l).unwrap();
                let got: String = lands(&w, WARPS[b]);
                n += 1;
                if got != *want {
                    wrong.push(format!("{boss} behind {}: {got}, not {want}", DUNGEONS[spot].name));
                }
            }
        }
        eprintln!("blue warps on the wrong side: {} of {n}", wrong.len());
        assert!(wrong.is_empty(), "{wrong:#?}");
        apply(&mut w, &Layout::vanilla()).unwrap();
        assert_eq!(fresh, w.exits.iter().map(|e| e.to).collect::<Vec<RegionId>>());
    }

    #[test]
    fn twinrova_behind_dodongos_door_leaves_for_death_mountain() {
        let d: Data = Data::load().unwrap();
        let mut w: World = world(&d).unwrap();
        assert_eq!(lands(&w, "Twinrova Blue Warp"), "Desert Colossus");
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find("Dodongos Cavern").unwrap(), find("Spirit Temple").unwrap());
        apply(&mut w, &l).unwrap();
        assert_eq!(lands(&w, "Twinrova Blue Warp"), "Death Mountain");
        assert_eq!(lands(&w, "King Dodongo Blue Warp"), "Desert Colossus");
    }

    #[test]
    fn layouts_that_lean_on_a_warp_to_the_boss_dungeons_own_door_are_refused() {
        let d: Data = Data::load().unwrap();
        let mut w: World = world(&d).unwrap();
        let h: Have = all(&d, &w);
        let (_, base): (bool, Vec<bool>) = reach(&w, &h);
        let x: Wires = wires(&w).unwrap();
        let mut doors: Wires = x.clone();
        doors.warp.clear();
        let cat: Cat = load().unwrap();
        for (a, b) in [("Deku Tree", "Jabu Jabus Belly"), ("Forest Temple", "Shadow Temple"), ("Fire Temple", "Shadow Temple"), ("Water Temple", "Shadow Temple")] {
            let mut l: Layout = Layout::vanilla();
            l.at.swap(find(a).unwrap(), find(b).unwrap());
            assert!(ages_fit(&cat, &l).unwrap().is_empty());
            let mut good: Vec<bool> = Vec::new();
            for t in [&doors, &x] {
                wire(&mut w, &x, &Layout::vanilla());
                wire(&mut w, t, &l);
                let (won, got): (bool, Vec<bool>) = reach(&w, &h);
                good.push(won && keeps(&base, &got) && keys_fit(&w, &h));
            }
            assert_eq!(good, vec![true, false], "{a} and {b}");
        }
    }

    #[test]
    fn picked_layouts_keep_every_location_and_the_goal() {
        let d: Data = Data::load().unwrap();
        let w0: World = world(&d).unwrap();
        let h: Have = all(&d, &w0);
        let (_, base): (bool, Vec<bool>) = reach(&w0, &h);
        let mut moved: usize = 0;
        for n in 0..6 {
            let mut w: World = world(&d).unwrap();
            let l: Layout = pick(&mut w, Mode::Dungeons, &format!("pick {n}"), &h).unwrap();
            let (won, got): (bool, Vec<bool>) = reach(&w, &h);
            assert!(won && keeps(&base, &got), "{n}");
            assert!(ages_fit(&load().unwrap(), &l).unwrap().is_empty());
            moved += l.moved();
            let mut v: World = world(&d).unwrap();
            apply(&mut v, &l).unwrap();
            for (a, b) in v.exits.iter().zip(w.exits.iter()) {
                assert_eq!(a.to, b.to);
            }
        }
        assert!(moved > 6);
    }

    #[test]
    fn shuffled_keys_of_a_place_that_is_no_dungeon_leave_the_entrances_free_to_move() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: Data = Data::load().unwrap();
        let key: &str = "Small Key (Treasure Chest Game)";
        for (setting, value) in [("shuffle_entrances", Value::s("dungeons")), ("grotto_shuffle", Value::Bool(true)), (crate::boss_shuffle::SETTING, Value::s(crate::boss_shuffle::FULL))] {
            let mut s: Settings = Settings::default();
            s.set("shuffle_treasure_reward", Value::s("keys")).unwrap();
            s.set(setting, value).unwrap();
            for n in 0..3 {
                let g: Generated = generate_data(&d, &s, &format!("side keys {n}"), &GenOpts::default()).unwrap_or_else(|e| panic!("{setting} {n}: {e}"));
                assert!(g.seed_file.placements.values().any(|i| i == key), "{setting} {n}: {key} is shuffled");
            }
        }
    }

    #[test]
    fn a_child_only_door_cannot_hold_an_adult_dungeon() {
        let d: Data = Data::load().unwrap();
        let mut w: World = world(&d).unwrap();
        let h: Have = all(&d, &w);
        let (_, base): (bool, Vec<bool>) = reach(&w, &h);
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find("Jabu Jabus Belly").unwrap(), find("Fire Temple").unwrap());
        apply(&mut w, &l).unwrap();
        let (_, got): (bool, Vec<bool>) = reach(&w, &h);
        assert!(!keeps(&base, &got));
    }
}
