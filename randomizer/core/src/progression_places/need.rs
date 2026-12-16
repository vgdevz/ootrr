use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::error::Res;
use crate::logic_items::ItemId;
use crate::rng::Rng;
use crate::search::{explore, Search};
use crate::slice::data::Data;
use crate::slice::fit::{Fit, Grid};
use crate::slice::support::Plan;
use crate::slice::watch::Watch;
use crate::world::{LocId, Placement, World};

use super::{pinned, pinned_item, progression, reserved};

pub const ROUNDS: usize = 16;
pub const TRIES: usize = 40;
pub const FILL_TRIES: u32 = 80;
pub const ROUTE_TRIES: usize = 6;

pub fn needed(w: &World, place: &Placement) -> Option<BS<LocId>> {
    let sp: crate::spoiler::Spoiler = crate::spoiler::playthrough(w, place).ok()?;
    Some(sp.spheres.into_iter().flatten().map(|(l, _)| l).collect())
}

fn give(held: &[(LocId, Option<ItemId>)]) -> Vec<ItemId> {
    held.iter().filter_map(|x| x.1).collect()
}

pub fn estimate(
    d: &Data,
    w: &World,
    p: &Plan,
    place: &Placement,
    free: &[LocId],
    unlocks: &[(LocId, ItemId)],
    caps: &[(LocId, ItemId)],
) -> Option<BS<LocId>> {
    let mut keep: Placement = place.clone();
    let mut held: Vec<(LocId, Option<ItemId>)> = Vec::with_capacity(free.len());
    for l in free {
        held.push((*l, keep.item[*l].take()));
    }
    if !explore(w, &keep, &give(&held)).won() {
        return None;
    }
    let unlock_locs: BS<LocId> = unlocks.iter().map(|x| x.0).collect();
    let cap_locs: BS<LocId> = caps.iter().map(|x| x.0).collect();
    let mut t0: Vec<usize> = Vec::new();
    let mut t1: Vec<usize> = Vec::new();
    let mut t2: Vec<usize> = Vec::new();
    let mut out: BS<LocId> = BS::new();
    for k in (0..held.len()).rev() {
        let Some(it) = held[k].1 else {
            continue;
        };
        if !w.items.adv[it] {
            continue;
        }
        if unlock_locs.contains(&held[k].0) {
            out.insert(held[k].0);
            continue;
        }
        if !progression(d, &p.places, &w.items.names[it]) {
            t0.push(k);
        } else if cap_locs.contains(&held[k].0) {
            t1.push(k);
        } else {
            t2.push(k);
        }
    }
    for k in t0.into_iter().chain(t1).chain(t2) {
        let Some(it) = held[k].1 else {
            continue;
        };
        held[k].1 = None;
        if !explore(w, &keep, &give(&held)).won() {
            held[k].1 = Some(it);
            out.insert(held[k].0);
        }
    }
    Some(out)
}

pub(crate) fn sphere_of(w: &World, place: &Placement, free: &[LocId]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![usize::MAX; w.locs.len()];
    let mut s: Search = Search::new(w);
    let mut n: usize = 0;
    let mut found: Vec<LocId> = s.settle(place, false);
    for l in free {
        if out[*l] == usize::MAX && s.loc_access(*l) {
            out[*l] = n;
        }
    }
    while !found.is_empty() {
        for l in &found {
            if let Some(i) = place.get(*l) {
                s.add(i, 1);
            }
        }
        n += 1;
        found = s.settle(place, false);
        for l in free {
            if out[*l] == usize::MAX && s.loc_access(*l) {
                out[*l] = n;
            }
        }
    }
    out
}

type Route = (Vec<usize>, Vec<usize>, Vec<usize>, Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Core,
    CoreChest,
    Pinned,
    Rest,
}

pub struct Fallbacks {
    pub unlocks: Vec<(LocId, ItemId)>,
    pub caps: Vec<(LocId, ItemId)>,
    pub chest_counts: BM<ItemId, usize>,
    pub vanilla_stays: Vec<(LocId, ItemId)>,
}

pub struct Ctx<'a> {
    pub d: &'a Data,
    pub w: &'a World,
    pub p: &'a Plan,
    pub free: &'a [LocId],
    pub fixed: &'a [LocId],
    pub ok: &'a dyn Fn(ItemId, LocId) -> bool,
}

pub struct Filled {
    pub place: Placement,
    pub stays: Vec<(LocId, ItemId)>,
}

impl Ctx<'_> {
    fn name(&self, l: LocId) -> &str {
        &self.w.locs[l].name
    }

    pub fn shut(&self, l: LocId, i: ItemId) -> bool {
        let name: &str = self.name(l);
        self.p.places.is_off(self.d, name) && !pinned(self.d, self.p, name, &self.w.items.names[i])
    }

    pub fn open(&self, l: LocId) -> bool {
        let name: &str = self.name(l);
        !self.p.places.is_off(self.d, name) && !reserved(self.d, self.p, name) && !self.p.excluded.iter().any(|e| e == name)
    }

    pub fn chest_open(&self, l: LocId) -> bool {
        let name: &str = self.name(l);
        super::box_of(self.d, name).is_ok_and(|b| b == "chests") && !reserved(self.d, self.p, name) && !self.p.excluded.iter().any(|e| e == name)
    }

    pub fn stays(&self, base: &Placement, taken: &[(LocId, ItemId)]) -> Vec<(LocId, ItemId)> {
        let (mut unlocks, caps): (Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>) = self.stays_split(base, taken);
        unlocks.extend(caps);
        unlocks
    }

    pub fn stays_split(&self, base: &Placement, taken: &[(LocId, ItemId)]) -> (Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>) {
        let open_locs: Vec<LocId> = self.free.iter().copied().filter(|l| self.open(*l) && !taken.iter().any(|(x, _)| x == l)).collect();
        self.stays_for(base, taken, &open_locs)
    }

    pub fn fallbacks(&self, base: &Placement, taken: &[(LocId, ItemId)]) -> Fallbacks {
        let open_locs: Vec<LocId> = self.free.iter().copied().filter(|l| self.open(*l) && !taken.iter().any(|(x, _)| x == l)).collect();
        let (unlocks, caps): (Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>) = self.stays_for(base, taken, &open_locs);
        let open_chests: Vec<LocId> = self.free.iter().copied().filter(|l| self.chest_open(*l) && !taken.iter().any(|(x, _)| x == l)).collect();
        if self.p.places.off.contains(&"chests") && !open_chests.is_empty() && !(unlocks.is_empty() && caps.is_empty()) {
            let mut open_plus: Vec<LocId> = open_locs;
            open_plus.extend(open_chests);
            let (u_van, c_van): (Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>) = self.stays_for(base, taken, &open_plus);
            let mut need_fb: BM<ItemId, usize> = BM::new();
            for (_, i) in unlocks.iter().chain(caps.iter()) {
                *need_fb.entry(*i).or_insert(0) += 1;
            }
            let mut van_cnt: BM<ItemId, usize> = BM::new();
            for (_, i) in u_van.iter().chain(c_van.iter()) {
                *van_cnt.entry(*i).or_insert(0) += 1;
            }
            let mut chest_counts: BM<ItemId, usize> = BM::new();
            for (i, m) in need_fb {
                let v: usize = van_cnt.get(&i).copied().unwrap_or(0);
                if m > v {
                    chest_counts.insert(i, m - v);
                }
            }
            let mut vanilla_stays: Vec<(LocId, ItemId)> = u_van;
            vanilla_stays.extend(c_van);
            Fallbacks { unlocks, caps, chest_counts, vanilla_stays }
        } else {
            let mut vanilla_stays: Vec<(LocId, ItemId)> = unlocks.clone();
            vanilla_stays.extend(caps.iter().copied());
            Fallbacks { unlocks, caps, chest_counts: BM::new(), vanilla_stays }
        }
    }

    fn stays_for(&self, base: &Placement, taken: &[(LocId, ItemId)], open_locs: &[LocId]) -> (Vec<(LocId, ItemId)>, Vec<(LocId, ItemId)>) {
        let mut fixed_base: Placement = base.clone();
        let mut pool_adv: Vec<ItemId> = Vec::new();
        for l in self.free {
            if let Some(i) = fixed_base.item[*l].take()
                && self.w.items.adv[i]
            {
                pool_adv.push(i);
            }
        }
        for (l, i) in taken {
            if let Some(pos) = pool_adv.iter().position(|x| x == i) {
                pool_adv.swap_remove(pos);
            }
            fixed_base.put(*l, *i);
        }
        let mut unlocks: Vec<(LocId, ItemId)> = Vec::new();
        if !open_locs.is_empty() {
            loop {
                let s0: Search = explore(self.w, &fixed_base, &[]);
                if open_locs.iter().any(|b| s0.loc_access(*b)) {
                    break;
                }
                let mut best_open: Option<(usize, LocId, ItemId)> = None;
                let mut best_grow: Option<(usize, LocId, ItemId)> = None;
                let base_reach: usize = self.free.iter().filter(|l| s0.loc_access(**l)).count();
                for l in self.free {
                    if !s0.loc_access(*l) || unlocks.iter().any(|(x, _)| x == l) || taken.iter().any(|(x, _)| x == l) {
                        continue;
                    }
                    let Some(i) = base.get(*l) else {
                        continue;
                    };
                    let name: &str = self.name(*l);
                    let item: &str = &self.w.items.names[i];
                    if !self.w.items.adv[i] || !progression(self.d, &self.p.places, item) || pinned_item(self.d, self.p, item) || self.p.excluded.iter().any(|e| e == name) {
                        continue;
                    }
                    if taken.iter().any(|(_, y)| *y == i) || !(self.ok)(i, *l) {
                        continue;
                    }
                    let mut next_base: Placement = fixed_base.clone();
                    next_base.put(*l, i);
                    let s1: Search = explore(self.w, &next_base, &[]);
                    let open_n: usize = open_locs.iter().filter(|b| s1.loc_access(**b)).count();
                    if open_n > best_open.map_or(0, |x| x.0) {
                        best_open = Some((open_n, *l, i));
                    }
                    let grow_n: usize = self.free.iter().filter(|x| s1.loc_access(**x)).count();
                    if grow_n > base_reach && grow_n > best_grow.map_or(0, |x| x.0) {
                        best_grow = Some((grow_n, *l, i));
                    }
                }
                let pick: Option<(LocId, ItemId)> = best_open.map(|(_, l, i)| (l, i)).or_else(|| best_grow.map(|(_, l, i)| (l, i)));
                let Some((l, i)) = pick else {
                    break;
                };
                unlocks.push((l, i));
                fixed_base.put(l, i);
                if let Some(pos) = pool_adv.iter().position(|x| *x == i) {
                    pool_adv.swap_remove(pos);
                }
            }
        }
        let mut by_item: BM<ItemId, Vec<LocId>> = BM::new();
        let mut order: Vec<ItemId> = Vec::new();
        for l in self.free {
            let Some(i) = base.get(*l) else {
                continue;
            };
            let name: &str = self.name(*l);
            let item: &str = &self.w.items.names[i];
            if !self.w.items.adv[i] || !progression(self.d, &self.p.places, item) || pinned_item(self.d, self.p, item) || self.p.excluded.iter().any(|e| e == name) {
                continue;
            }
            if taken.iter().any(|(x, y)| x == l || *y == i) || unlocks.iter().any(|(x, _)| x == l) || !(self.ok)(i, *l) {
                continue;
            }
            if !by_item.contains_key(&i) {
                order.push(i);
            }
            by_item.entry(i).or_default().push(*l);
        }
        let mut caps: Vec<(LocId, ItemId)> = Vec::new();
        loop {
            let before: usize = caps.len();
            for i in &order {
                let Some(all_locs) = by_item.get(i) else {
                    continue;
                };
                let locs: Vec<LocId> = all_locs.iter().copied().filter(|l| !caps.iter().any(|(x, _)| x == l)).collect();
                if locs.is_empty() {
                    continue;
                }
                let k: usize = locs.len();
                let cands: Vec<LocId> = open_locs.iter().copied().filter(|b| (self.ok)(*i, *b)).collect();
                if cands.is_empty() {
                    for l in locs {
                        caps.push((l, *i));
                        fixed_base.put(l, *i);
                        if let Some(pos) = pool_adv.iter().position(|x| x == i) {
                            pool_adv.swap_remove(pos);
                        }
                    }
                    continue;
                }
                let others: Vec<ItemId> = pool_adv.iter().copied().filter(|x| x != i).collect();
                let mut must_stay: usize = 0;
                let mut van_at: Vec<usize> = vec![usize::MAX; k];
                for c in 0..k {
                    let mut bag: Vec<ItemId> = others.clone();
                    bag.extend(std::iter::repeat_n(*i, c));
                    let s: Search = explore(self.w, &fixed_base, &bag);
                    let rc: usize = cands.iter().filter(|b| s.loc_access(**b)).count();
                    must_stay = must_stay.max((c + 1).saturating_sub(rc));
                    for (idx, l) in locs.iter().enumerate() {
                        if van_at[idx] == usize::MAX && s.loc_access(*l) {
                            van_at[idx] = c;
                        }
                    }
                    if rc >= k && must_stay == 0 {
                        break;
                    }
                }
                if must_stay > 0 {
                    let mut picked: Vec<(usize, usize, LocId)> = locs.iter().enumerate().map(|(idx, l)| (van_at[idx], idx, *l)).collect();
                    picked.sort_unstable();
                    for (_, _, l) in picked.into_iter().take(must_stay) {
                        caps.push((l, *i));
                        fixed_base.put(l, *i);
                        if let Some(pos) = pool_adv.iter().position(|x| x == i) {
                            pool_adv.swap_remove(pos);
                        }
                    }
                }
            }
            if caps.len() == before {
                break;
            }
        }
        (unlocks, caps)
    }

    pub fn wrong(&self, got: &Placement, need: &BS<LocId>, stay: &[LocId], chest_counts: &BM<ItemId, usize>) -> Vec<LocId> {
        let mut rem: BM<ItemId, usize> = chest_counts.clone();
        let mut out: Vec<LocId> = Vec::new();
        for l in self.free.iter().copied() {
            if !need.contains(&l) || self.fixed.contains(&l) || stay.contains(&l) {
                continue;
            }
            let Some(i) = got.get(l) else {
                continue;
            };
            if !self.shut(l, i) {
                continue;
            }
            if self.chest_open(l)
                && let Some(c) = rem.get_mut(&i)
                && *c > 0
            {
                *c -= 1;
                continue;
            }
            out.push(l);
        }
        out
    }

    fn pick_route(
        &self,
        base: &Placement,
        plan: &[(LocId, ItemId)],
        fb: &Fallbacks,
        rng: &mut Rng,
        shuffle: bool,
    ) -> Option<Route> {
        let mut fixed0: Placement = base.clone();
        let mut entries: Vec<(LocId, ItemId)> = Vec::with_capacity(self.free.len());
        for l in self.free {
            if let Some(i) = fixed0.item[*l].take() {
                entries.push((*l, i));
            }
        }
        for (l, i) in plan {
            if let Some(pos) = entries.iter().position(|(_, x)| x == i) {
                entries.swap_remove(pos);
            }
            fixed0.put(*l, *i);
        }
        let unlock_locs: BS<LocId> = fb.unlocks.iter().map(|x| x.0).collect();
        let cap_locs: BS<LocId> = fb.caps.iter().map(|x| x.0).collect();
        let van_locs: BS<LocId> = fb.vanilla_stays.iter().map(|x| x.0).collect();
        let mut active: Vec<bool> = entries.iter().map(|(_, i)| self.w.items.adv[*i]).collect();
        let stays_place = |act: &[bool]| -> (Placement, Vec<ItemId>) {
            let mut pl: Placement = fixed0.clone();
            let mut bag: Vec<ItemId> = Vec::new();
            for (k, (l, i)) in entries.iter().enumerate() {
                if !act[k] {
                    continue;
                }
                if van_locs.contains(l) {
                    pl.put(*l, *i);
                } else {
                    bag.push(*i);
                }
            }
            (pl, bag)
        };
        let wins = |act: &[bool]| -> bool {
            let (pl, bag): (Placement, Vec<ItemId>) = stays_place(act);
            explore(self.w, &pl, &bag).won()
        };
        if !wins(&active) {
            return None;
        }
        let mut t0: Vec<usize> = Vec::new();
        let mut t1: Vec<usize> = Vec::new();
        let mut t2: Vec<usize> = Vec::new();
        for (k, (l, i)) in entries.iter().enumerate() {
            if !active[k] || unlock_locs.contains(l) {
                continue;
            }
            let item: &str = &self.w.items.names[*i];
            if !progression(self.d, &self.p.places, item) && !pinned_item(self.d, self.p, item) {
                t0.push(k);
            } else if cap_locs.contains(l) {
                t1.push(k);
            } else {
                t2.push(k);
            }
        }
        if shuffle {
            rng.shuffle(&mut t0);
            rng.shuffle(&mut t1);
            rng.shuffle(&mut t2);
        } else {
            t0.reverse();
            t1.reverse();
            t2.reverse();
        }
        for k in t0.into_iter().chain(t1).chain(t2) {
            active[k] = false;
            if !wins(&active) {
                active[k] = true;
            }
        }
        let mut stay_used: Vec<(LocId, ItemId)> = Vec::new();
        let mut core: Vec<usize> = Vec::new();
        let mut core_chest: Vec<usize> = Vec::new();
        let mut pinned_used: Vec<usize> = Vec::new();
        let mut rem_chest: BM<ItemId, usize> = fb.chest_counts.clone();
        for (k, (l, i)) in entries.iter().enumerate() {
            if !active[k] {
                continue;
            }
            let item: &str = &self.w.items.names[*i];
            if pinned_item(self.d, self.p, item) {
                pinned_used.push(k);
            } else if van_locs.contains(l) {
                stay_used.push((*l, *i));
            } else if let Some(c) = rem_chest.get_mut(i)
                && *c > 0
            {
                *c -= 1;
                core_chest.push(k);
            } else {
                core.push(k);
            }
        }
        let mut fixed1: Placement = fixed0.clone();
        for (l, i) in &stay_used {
            fixed1.put(*l, *i);
        }
        let open_ticked: Vec<LocId> = self
            .free
            .iter()
            .copied()
            .filter(|l| self.open(*l) && !plan.iter().any(|x| x.0 == *l) && !stay_used.iter().any(|x| x.0 == *l))
            .collect();
        let mut extra_items: Vec<ItemId> = pinned_used.iter().map(|k| entries[*k].1).collect();
        extra_items.extend(core_chest.iter().map(|k| entries[*k].1));
        let reach_with = |cr: &[usize]| -> usize {
            let mut bag: Vec<ItemId> = extra_items.clone();
            bag.extend(cr.iter().map(|k| entries[*k].1));
            let s: Search = explore(self.w, &fixed1, &bag);
            open_ticked.iter().filter(|l| s.loc_access(**l)).count()
        };
        let mut reach_n: usize = reach_with(&core);
        while reach_n < core.len() && core.len() < open_ticked.len() {
            let mut best: Option<(usize, usize)> = None;
            for (k, (l, i)) in entries.iter().enumerate() {
                if active[k] || !self.w.items.adv[*i] || unlock_locs.contains(l) || cap_locs.contains(l) || pinned_item(self.d, self.p, &self.w.items.names[*i]) {
                    continue;
                }
                if !open_ticked.iter().any(|b| (self.ok)(*i, *b)) {
                    continue;
                }
                core.push(k);
                let rn: usize = reach_with(&core);
                core.pop();
                if rn > reach_n + 1 && rn > best.map_or(0, |x| x.1) {
                    best = Some((k, rn));
                }
            }
            let Some((k, rn)) = best else {
                break;
            };
            active[k] = true;
            core.push(k);
            reach_n = rn;
        }
        Some((core, core_chest, pinned_used, stay_used, entries))
    }

    fn guided_once(
        &self,
        base: &Placement,
        plan: &[(LocId, ItemId)],
        fb: &Fallbacks,
        rng: &mut Rng,
        shuffle_route: bool,
    ) -> Option<Filled> {
        let open_count: usize = self.free.iter().filter(|l| self.open(**l) && !plan.iter().any(|x| x.0 == **l)).count();
        let mut picked: Option<Route> = None;
        let tries: usize = if shuffle_route { ROUTE_TRIES } else { 1 };
        for t in 0..tries {
            let cand: Route = self.pick_route(base, plan, fb, rng, shuffle_route && t + 1 < tries)?;
            let fits: bool = cand.0.len() <= open_count;
            let better: bool = match &picked {
                None => true,
                Some(prev) => cand.0.len() < prev.0.len(),
            };
            if better {
                picked = Some(cand);
            }
            if fits {
                break;
            }
        }
        let (core_orig, core_chest_orig, pinned_orig, stay_used, entries): Route = picked?;
        let core_set: BS<usize> = core_orig.into_iter().collect();
        let chest_set: BS<usize> = core_chest_orig.into_iter().collect();
        let pinned_set: BS<usize> = pinned_orig.into_iter().collect();
        let stay_set: BS<LocId> = stay_used.iter().map(|x| x.0).collect();
        let mut fixed: Placement = base.clone();
        for l in self.free {
            fixed.item[*l] = None;
        }
        for (l, i) in plan.iter().chain(stay_used.iter()) {
            fixed.put(*l, *i);
        }
        let open_all: Vec<LocId> = self.free.iter().copied().filter(|l| !plan.iter().any(|x| x.0 == *l) && !stay_set.contains(l)).collect();
        let mut pool_rem: Vec<(ItemId, Role)> = Vec::with_capacity(open_all.len());
        let mut used_stay: Vec<LocId> = Vec::new();
        for (k, (l, i)) in entries.iter().enumerate() {
            if stay_set.contains(l) && !used_stay.contains(l) {
                used_stay.push(*l);
                continue;
            }
            let role: Role = if core_set.contains(&k) {
                Role::Core
            } else if chest_set.contains(&k) {
                Role::CoreChest
            } else if pinned_set.contains(&k) {
                Role::Pinned
            } else {
                Role::Rest
            };
            pool_rem.push((*i, role));
        }
        if pool_rem.len() != open_all.len() {
            return None;
        }
        let mut kinds: Vec<ItemId> = Vec::new();
        let mut kind_keys: Vec<(ItemId, Role)> = Vec::new();
        let mut kind_of: Vec<usize> = Vec::with_capacity(pool_rem.len());
        let mut ok_rows: Vec<Vec<bool>> = Vec::new();
        for (it, role) in &pool_rem {
            let eff: Role = match role {
                Role::Core => Role::Core,
                Role::CoreChest => Role::CoreChest,
                Role::Pinned | Role::Rest => Role::Rest,
            };
            let key: (ItemId, Role) = (*it, eff);
            let k: usize = match kind_keys.iter().position(|x| *x == key) {
                Some(k) => k,
                None => {
                    kind_keys.push(key);
                    kinds.push(*it);
                    ok_rows.push(
                        open_all
                            .iter()
                            .map(|l| {
                                (self.ok)(*it, *l)
                                    && match eff {
                                        Role::Core => self.open(*l),
                                        Role::CoreChest => self.open(*l) || self.chest_open(*l),
                                        Role::Pinned | Role::Rest => true,
                                    }
                            })
                            .collect(),
                    );
                    kinds.len() - 1
                }
            };
            kind_of.push(k);
        }
        let g: Grid = Grid { kinds, kind_of, ok: ok_rows };
        let mut f: Fit = Fit::new(&g);
        if !f.full() {
            return None;
        }
        let mut must: Vec<usize> = (0..pool_rem.len()).filter(|p| pool_rem[*p].1 != Role::Rest).collect();
        rng.shuffle(&mut must);
        must.sort_by_key(|p| (pool_rem[*p].1 == Role::CoreChest, g.room(*p)));
        let mut assumed: Search = Search::new(self.w);
        assumed.settle(&fixed, true);
        for p in &must {
            let it: ItemId = pool_rem[*p].0;
            if self.w.items.adv[it] {
                assumed.add(it, 1);
            }
        }
        let mut avail: Vec<usize> = (0..open_all.len()).collect();
        let mut place: Placement = fixed;
        for p in &must {
            let it: ItemId = pool_rem[*p].0;
            let adv: bool = self.w.items.adv[it];
            let mx: Option<Search> = if adv {
                assumed.remove(it);
                let mut m: Search = assumed.clone();
                m.settle(&place, true);
                Some(m)
            } else {
                None
            };
            rng.shuffle(&mut avail);
            let item_name: &str = &self.w.items.names[it];
            let fam: Option<&str> = self.d.family(item_name);
            let mut chosen: Option<usize> = None;
            for pass in 0..usize::from(fam.is_some()) + 1 {
                for (k, x) in avail.iter().enumerate() {
                    let loc: LocId = open_all[*x];
                    if pass == 0
                        && let Some(f_name) = fam
                        && crate::slice::tier_order::fixed_spot(self.d, self.name(loc))
                        && !crate::pickup_tiers::runtime(self.d, self.name(loc), f_name)
                    {
                        continue;
                    }
                    if !g.fits(*p, *x) || mx.as_ref().is_some_and(|m| !m.loc_access(loc)) {
                        continue;
                    }
                    if f.take(*p, *x) {
                        chosen = Some(k);
                        break;
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            let k: usize = chosen?;
            let x: usize = avail.swap_remove(k);
            place.put(open_all[x], it);
        }
        if !explore(self.w, &place, &[]).won() {
            return None;
        }
        let spheres: Vec<usize> = sphere_of(self.w, &place, &open_all);
        let mut rest_adv: Vec<usize> = Vec::new();
        let mut rest_junk: Vec<usize> = Vec::new();
        for p in 0..pool_rem.len() {
            if must.contains(&p) {
                continue;
            }
            if self.w.items.adv[pool_rem[p].0] {
                rest_adv.push(p);
            } else {
                rest_junk.push(p);
            }
        }
        rng.shuffle(&mut rest_adv);
        rest_adv.sort_by_key(|p| g.room(*p));
        let mut assumed2: Search = Search::new(self.w);
        assumed2.settle(&place, true);
        for p in &rest_adv {
            assumed2.add(pool_rem[*p].0, 1);
        }
        for p in rest_adv {
            let it: ItemId = pool_rem[p].0;
            assumed2.remove(it);
            let mut mx: Search = assumed2.clone();
            mx.settle(&place, true);
            rng.shuffle(&mut avail);
            avail.sort_by_key(|x| std::cmp::Reverse(spheres[open_all[*x]]));
            let item_name: &str = &self.w.items.names[it];
            let fam: Option<&str> = self.d.family(item_name);
            let mut chosen: Option<usize> = None;
            for pass in 0..usize::from(fam.is_some()) + 1 {
                for (k, x) in avail.iter().enumerate() {
                    let loc: LocId = open_all[*x];
                    if pass == 0
                        && let Some(f_name) = fam
                        && crate::slice::tier_order::fixed_spot(self.d, self.name(loc))
                        && !crate::pickup_tiers::runtime(self.d, self.name(loc), f_name)
                    {
                        continue;
                    }
                    if !g.fits(p, *x) || !mx.loc_access(loc) {
                        continue;
                    }
                    if f.take(p, *x) {
                        chosen = Some(k);
                        break;
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            let k: usize = chosen?;
            let x: usize = avail.swap_remove(k);
            place.put(open_all[x], it);
        }
        rng.shuffle(&mut rest_junk);
        rest_junk.sort_by_key(|p| g.room(*p));
        rng.shuffle(&mut avail);
        let mut greedy_place: Placement = place.clone();
        let mut greedy_avail: Vec<usize> = avail.clone();
        let mut greedy_ok: bool = true;
        for p in &rest_junk {
            let it: ItemId = pool_rem[*p].0;
            if let Some(k) = greedy_avail.iter().position(|x| g.fits(*p, *x)) {
                let x: usize = greedy_avail.swap_remove(k);
                greedy_place.put(open_all[x], it);
            } else {
                greedy_ok = false;
                break;
            }
        }
        if greedy_ok {
            place = greedy_place;
        } else {
            for p in rest_junk {
                let it: ItemId = pool_rem[p].0;
                rng.shuffle(&mut avail);
                let mut chosen: Option<usize> = None;
                for (k, x) in avail.iter().enumerate() {
                    if g.fits(p, *x) && f.take(p, *x) {
                        chosen = Some(k);
                        break;
                    }
                }
                let k: usize = chosen?;
                let x: usize = avail.swap_remove(k);
                place.put(open_all[x], it);
            }
        }
        Some(Filled { place, stays: stay_used })
    }

    pub fn fill(
        &self,
        base: &Placement,
        plan: &[(LocId, ItemId)],
        fb: &Fallbacks,
        keep: &dyn Fn(&Placement) -> bool,
        rng: &mut Rng,
        watch: &Watch,
    ) -> Res<Option<Filled>> {
        for attempt in 0..FILL_TRIES {
            watch.tick()?;
            let shuffle_route: bool = attempt % 4 != 3;
            let Some(mut got) = self.guided_once(base, plan, fb, rng, shuffle_route) else {
                continue;
            };
            if keep(&got.place) {
                return Ok(Some(got));
            }
            if crate::slice::tier_fix::active(self.d, self.w, self.free) {
                let mut held: Vec<LocId> = plan.iter().map(|x| x.0).chain(got.stays.iter().map(|x| x.0)).collect();
                if let Some(n) = needed(self.w, &got.place) {
                    held.extend(n.iter().copied());
                }
                let tc: crate::slice::tier_fix::Ctx = crate::slice::tier_fix::Ctx { d: self.d, w: self.w, free: self.free, keep: &held, ok: self.ok };
                if let Some(repaired) = crate::slice::tier_fix::repair(&tc, &got.place, rng)?
                    && keep(&repaired)
                {
                    got.place = repaired;
                    return Ok(Some(got));
                }
            }
        }
        Ok(None)
    }

    pub fn spread(&self, got: &mut Placement, stay: &[LocId], chest_counts: &BM<ItemId, usize>, keep: &dyn Fn(&Placement) -> bool, rng: &mut Rng) -> Option<BS<LocId>> {
        for _ in 0..ROUNDS {
            let need: BS<LocId> = needed(self.w, got)?;
            let bad: Vec<LocId> = self.wrong(got, &need, stay, chest_counts);
            if bad.is_empty() {
                return Some(need);
            }
            let mut rem_chest: BM<ItemId, usize> = chest_counts.clone();
            for l in self.free.iter().copied() {
                if need.contains(&l)
                    && !self.fixed.contains(&l)
                    && !stay.contains(&l)
                    && self.chest_open(l)
                    && let Some(i) = got.get(l)
                    && self.shut(l, i)
                    && let Some(c) = rem_chest.get_mut(&i)
                    && *c > 0
                {
                    *c -= 1;
                }
            }
            let mut took: Vec<LocId> = Vec::new();
            let mut moved: bool = false;
            for a in bad {
                let Some(i) = got.get(a) else {
                    continue;
                };
                let mut without_a: Placement = got.clone();
                without_a.item[a] = None;
                let sa: Search = explore(self.w, &without_a, &[]);
                let mut done: bool = false;
                if sa.won() {
                    let sph: Vec<usize> = sphere_of(self.w, &without_a, self.free);
                    let sph_a: usize = sph[a];
                    let mut back: Vec<(bool, usize, LocId)> = Vec::new();
                    for z in self.free.iter().copied() {
                        if z == a || need.contains(&z) || took.contains(&z) || self.fixed.contains(&z) || self.open(z) {
                            continue;
                        }
                        if sph[z] < sph_a || (sph[z] == sph_a && z <= a) {
                            continue;
                        }
                        let Some(j) = got.get(z) else {
                            continue;
                        };
                        if self.w.items.adv[j] || !(self.ok)(i, z) || !(self.ok)(j, a) {
                            continue;
                        }
                        back.push((!sa.loc_access(z), sph[z], z));
                    }
                    rng.shuffle(&mut back);
                    back.sort_by_key(|(unreach, s, z)| (std::cmp::Reverse(*unreach), std::cmp::Reverse(*s), std::cmp::Reverse(*z)));
                    for (_, _, z) in back.into_iter().take(TRIES) {
                        let j: Option<ItemId> = got.item[z];
                        got.item[z] = Some(i);
                        got.item[a] = j;
                        if keep(got) {
                            took.push(z);
                            moved = true;
                            done = true;
                            break;
                        }
                        got.item[a] = Some(i);
                        got.item[z] = j;
                    }
                }
                if done {
                    continue;
                }
                let allow_chest: bool = rem_chest.get(&i).copied().unwrap_or(0) > 0;
                let mut r_light: Vec<LocId> = Vec::new();
                let mut r_heavy: Vec<LocId> = Vec::new();
                let mut o_light: Vec<LocId> = Vec::new();
                let mut o_heavy: Vec<LocId> = Vec::new();
                let mut c_light: Vec<LocId> = Vec::new();
                let mut c_heavy: Vec<LocId> = Vec::new();
                for b in self.free.iter().copied() {
                    let ok_open: bool = self.open(b);
                    let ok_chest: bool = !ok_open && allow_chest && self.chest_open(b);
                    if need.contains(&b) || took.contains(&b) || self.fixed.contains(&b) || (!ok_open && !ok_chest) || !(self.ok)(i, b) {
                        continue;
                    }
                    let Some(j) = got.get(b) else {
                        continue;
                    };
                    if !(self.ok)(j, a) {
                        continue;
                    }
                    let reach: bool = sa.loc_access(b);
                    let adv: bool = self.w.items.adv[j];
                    if ok_open {
                        match (reach, adv) {
                            (true, false) => r_light.push(b),
                            (true, true) => r_heavy.push(b),
                            (false, false) => o_light.push(b),
                            (false, true) => o_heavy.push(b),
                        }
                    } else if reach {
                        if adv { c_heavy.push(b); } else { c_light.push(b); }
                    }
                }
                rng.shuffle(&mut r_light);
                rng.shuffle(&mut r_heavy);
                rng.shuffle(&mut o_light);
                rng.shuffle(&mut o_heavy);
                rng.shuffle(&mut c_light);
                rng.shuffle(&mut c_heavy);
                let cands = r_light
                    .into_iter()
                    .chain(r_heavy)
                    .chain(o_light.into_iter().chain(o_heavy).take(TRIES))
                    .chain(c_light)
                    .chain(c_heavy);
                for b in cands {
                    let j: Option<ItemId> = got.item[b];
                    got.item[b] = Some(i);
                    got.item[a] = j;
                    if keep(got) {
                        took.push(b);
                        if !self.open(b)
                            && let Some(c) = rem_chest.get_mut(&i)
                        {
                            *c = c.saturating_sub(1);
                        }
                        moved = true;
                        break;
                    }
                    got.item[a] = Some(i);
                    got.item[b] = j;
                }
            }
            if !moved {
                return Some(need);
            }
        }
        needed(self.w, got)
    }
}
