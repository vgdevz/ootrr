use std::collections::{BTreeMap as Tree, BTreeSet as Set, HashMap as Map};

use crate::enemy_rando::data::{Age, Placement, Source};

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
        let base: &str = crate::custom_enemies::origin(at);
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

pub fn sides(a: Age) -> &'static [Age] {
    match a {
        Age::Child => &[Age::Child],
        Age::Adult => &[Age::Adult],
        Age::Both => &[Age::Child, Age::Adult],
    }
}

pub fn label(map: &str, a: Age) -> String {
    format!("{map}_{}", if a == Age::Child { "Child" } else { "Adult" })
}

pub fn census<'a>(rows: impl Iterator<Item = (&'a str, Age, &'a str)>) -> Tree<String, usize> {
    let mut by: Tree<String, Set<&'a str>> = Tree::new();
    for (map, age, kind) in rows {
        for s in sides(age) {
            by.entry(label(map, *s)).or_default().extend(loads(kind));
        }
    }
    by.into_iter().map(|(k, v)| (k, v.len())).collect()
}

pub struct Near<'a> {
    pub ps: Vec<&'a Placement>,
    pub groups: Vec<Vec<usize>>,
    pub names: Vec<String>,
    pub at: Map<&'a str, usize>,
    pub own: Vec<Set<&'a str>>,
    pub keep: Vec<Set<&'a str>>,
}

impl<'a> Near<'a> {
    pub fn of(ps: Vec<&'a Placement>, reserved: &[bool]) -> Near<'a> {
        let mut ids: Tree<String, usize> = Tree::new();
        let mut groups: Vec<Vec<usize>> = Vec::with_capacity(ps.len());
        for p in &ps {
            let mut gs: Vec<usize> = Vec::new();
            for s in sides(p.age) {
                let n: usize = ids.len();
                gs.push(*ids.entry(label(&p.map, *s)).or_insert(n));
            }
            groups.push(gs);
        }
        let mut names: Vec<String> = vec![String::new(); ids.len()];
        for (k, v) in ids {
            names[v] = k;
        }
        let mut own: Vec<Set<&'a str>> = vec![Set::new(); names.len()];
        let mut keep: Vec<Set<&'a str>> = vec![Set::new(); names.len()];
        for (i, p) in ps.iter().enumerate() {
            for &g in &groups[i] {
                if p.source == Source::Vanilla {
                    own[g].insert(p.kind.as_str());
                }
                if reserved.get(i).copied().unwrap_or(false) {
                    keep[g].extend(loads(p.kind.as_str()));
                }
            }
        }
        let at: Map<&'a str, usize> = ps.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
        Near { ps, groups, names, at, own, keep }
    }
}

pub struct Crowd<'a, 'g> {
    pub g: &'g Near<'a>,
    pub kind: Vec<Option<&'a str>>,
    seen: Vec<Tree<&'a str, u32>>,
}

fn put<'a>(t: &mut Tree<&'a str, u32>, k: Option<&'a str>, up: bool) {
    let Some(k) = k else {
        return;
    };
    for c in loads(k) {
        if up {
            *t.entry(c).or_insert(0) += 1;
        } else if let Some(n) = t.get_mut(c) {
            *n -= 1;
            if *n == 0 {
                t.remove(c);
            }
        }
    }
}

impl<'a, 'g> Crowd<'a, 'g> {
    pub fn new(g: &'g Near<'a>, placed: usize) -> Crowd<'a, 'g> {
        let mut c: Crowd<'a, 'g> = Crowd { g, kind: vec![None; g.ps.len()], seen: vec![Tree::new(); g.names.len()] };
        for v in 0..placed.min(g.ps.len()) {
            c.set(v, Some(g.ps[v].kind.as_str()));
        }
        c
    }

    pub fn node(&self, id: &str) -> Option<usize> {
        self.g.at.get(id).copied()
    }

    fn size(&self, g: usize, t: &Tree<&str, u32>) -> usize {
        self.g.keep[g].len() + t.keys().filter(|k| !self.g.keep[g].contains(*k)).count()
    }

    pub fn group(&self, g: usize) -> usize {
        self.size(g, &self.seen[g])
    }

    pub fn here(&self, v: usize) -> Set<&'a str> {
        self.g.groups[v].iter().flat_map(|g| self.seen[*g].keys().copied().chain(self.g.keep[*g].iter().copied())).collect()
    }

    pub fn native(&self, v: usize, k: &str) -> bool {
        self.g.groups[v].iter().any(|g| self.g.own[*g].contains(k))
    }

    pub fn kinds(&self, v: usize) -> usize {
        self.g.groups[v].iter().map(|g| self.group(*g)).max().unwrap_or(0)
    }

    pub fn fits(&self, v: usize, k: &str) -> bool {
        let old: Option<&'a str> = self.kind[v];
        if old == Some(k) {
            return true;
        }
        self.g.groups[v].iter().all(|&g| {
            let mut t: Tree<&str, u32> = self.seen[g].clone();
            put(&mut t, old, false);
            put(&mut t, Some(k), true);
            let after: usize = self.size(g, &t);
            after <= MAX_KINDS || after <= self.group(g)
        })
    }

    pub fn set(&mut self, v: usize, k: Option<&'a str>) {
        let old: Option<&'a str> = self.kind[v];
        for &g in &self.g.groups[v] {
            put(&mut self.seen[g], old, false);
            put(&mut self.seen[g], k, true);
        }
        self.kind[v] = k;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::{self as ed, Scope};
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};

    fn at(id: &str, kind: &str, x: f64, age: Age, source: Source) -> Placement {
        Placement {
            id: id.to_string(),
            hash: None,
            source,
            origin: if source == Source::Vanilla { crate::enemy_rando::data::Origin::Vanilla } else { crate::enemy_rando::data::Origin::Generated },
            gate: None,
            setting: None,
            shuffle: false,
            map: "M".to_string(),
            room: None,
            age,
            kind: kind.to_string(),
            scale: None,
            scope: Scope::Enemy,
            pos: [x, 0.0, 0.0],
            rot_y: 0.0,
            spot: None,
            drop: None,
            can_be_swapped: true,
            cannot_be_swapped_reason: None,
            always: false,
            behavior: None,
            generated: None,
        }
    }

    #[test]
    fn the_cap_counts_the_whole_map_and_age_whatever_the_distance() {
        let mut ps: Vec<Placement> = (0..MAX_KINDS).map(|i| at(&format!("p{i}"), &format!("K{i}"), i as f64 * 10_000.0, Age::Adult, Source::Extra)).collect();
        ps.push(at("far", "K0", 1.0e7, Age::Adult, Source::Extra));
        ps.push(at("kid", "K0", 0.0, Age::Child, Source::Extra));
        let g: Near = Near::of(ps.iter().collect(), &[]);
        let mut c: Crowd = Crowd::new(&g, ps.len());
        assert_eq!(c.kinds(0), MAX_KINDS);
        assert!(!c.fits(MAX_KINDS, "New"));
        assert!(c.fits(MAX_KINDS, "K5"));
        assert!(c.fits(MAX_KINDS + 1, "New"));
        c.set(1, Some("K0"));
        assert_eq!(c.kinds(0), MAX_KINDS - 1);
        assert!(c.fits(MAX_KINDS, "New"));
        let both: Placement = at("both", "K0", 0.0, Age::Both, Source::Extra);
        let mut qs: Vec<Placement> = ps.clone();
        qs.push(both);
        let h: Near = Near::of(qs.iter().collect(), &[]);
        let d: Crowd = Crowd::new(&h, qs.len());
        assert!(!d.fits(qs.len() - 1, "New"));
        assert_eq!(h.groups[qs.len() - 1].len(), 2);
    }

    #[test]
    fn admits_answers_as_the_crowd_does_for_a_placement_not_yet_set() {
        for n in [MAX_KINDS - 1, MAX_KINDS, MAX_KINDS + 2] {
            let mut ps: Vec<Placement> = (0..n).map(|i| at(&format!("p{i}"), &format!("K{i}"), 0.0, Age::Adult, Source::Extra)).collect();
            ps.push(at("slot", "x", 0.0, Age::Adult, Source::Extra));
            ps.push(at("g", "Enemy_Gohma_Egg", 0.0, Age::Adult, Source::Extra));
            let g: Near = Near::of(ps.iter().collect(), &[]);
            let c: Crowd = Crowd::new(&g, n);
            let seen: Set<&str> = (0..n).map(|i| ps[i].kind.as_str()).collect();
            for k in ["K0", "New", "Enemy_Gohma_Egg", "Enemy_Keese"] {
                assert_eq!(admits(&seen, k), c.fits(n, k), "{n} kinds, adding {k}");
            }
        }
    }

    #[test]
    fn a_spawner_counts_the_kinds_it_makes() {
        assert_eq!(loads("Enemy_Gohma_Egg"), vec!["Enemy_Gohma_Egg", "Enemy_Gohma_Larva"]);
        assert_eq!(loads("Enemy_MiddleBoss_FlareDancer").len(), 4);
        let mut ps: Vec<Placement> = (0..MAX_KINDS - 1).map(|i| at(&format!("p{i}"), &format!("K{i}"), 0.0, Age::Adult, Source::Extra)).collect();
        ps.push(at("x", "K0", 0.0, Age::Adult, Source::Extra));
        let g: Near = Near::of(ps.iter().collect(), &[]);
        let c: Crowd = Crowd::new(&g, ps.len());
        let v: usize = ps.len() - 1;
        assert!(c.fits(v, "Enemy_Wolfos"));
        assert!(!c.fits(v, "Enemy_Gohma_Egg"));
        let cn: Tree<String, usize> = census([("M", Age::Both, "Enemy_Peahat_AircraftCarrier"), ("M", Age::Adult, "Enemy_Peahat")].into_iter());
        assert_eq!((cn["M_Child"], cn["M_Adult"]), (2, 3));
    }

    #[test]
    fn the_maps_own_kinds_keep_their_places_and_an_over_cap_map_gains_none() {
        let n: usize = MAX_KINDS - 2;
        let mut ps: Vec<Placement> = (0..n).map(|i| at(&format!("v{i}"), &format!("N{i}"), 0.0, Age::Adult, Source::Vanilla)).collect();
        ps.push(at("x0", "N0", 0.0, Age::Adult, Source::Extra));
        ps.push(at("x1", "N0", 0.0, Age::Adult, Source::Extra));
        ps.push(at("x2", "N0", 0.0, Age::Adult, Source::Extra));
        let g: Near = Near::of(ps.iter().collect(), &vec![true; n]);
        let mut c: Crowd = Crowd::new(&g, ps.len());
        c.set(1, Some("N0"));
        assert_eq!(c.kinds(0), n);
        assert!(c.fits(n, "F1"));
        c.set(n, Some("F1"));
        c.set(n + 1, Some("F2"));
        assert!(!c.fits(n + 2, "F3"));
        assert!(c.fits(n + 2, "N1") && c.native(n + 2, "N1") && !c.native(n + 2, "F1"));
        let k: usize = MAX_KINDS + 3;
        let over: Vec<Placement> = (0..k).map(|i| at(&format!("o{i}"), &format!("K{i}"), 0.0, Age::Child, Source::Vanilla)).collect();
        let h: Near = Near::of(over.iter().collect(), &vec![true; k]);
        let mut d: Crowd = Crowd::new(&h, over.len());
        assert!((0..k).all(|v| !d.fits(v, "New") && d.fits(v, "K1")));
        d.set(0, Some("K1"));
        assert_eq!(d.kinds(0), k);
        assert!(!d.fits(0, "New"));
    }

    #[test]
    fn every_spawner_and_child_is_named_by_the_data_or_the_game() {
        let d: &ed::Data = ed::data().unwrap();
        for (k, kids) in SPAWNS {
            assert!(d.kind(k).is_some() || SPAWNS.iter().any(|x| x.1.contains(k)), "{k} is in no enemy kinds row");
            assert!(!kids.is_empty() && !kids.contains(k), "{k}");
        }
        let keys: Set<&str> = SPAWNS.iter().map(|x| x.0).collect();
        assert_eq!(keys.len(), SPAWNS.len());
    }

    fn refs(data: &[u8], holder: bool) -> Set<String> {
        let s: String = String::from_utf8_lossy(data).into_owned();
        let mut out: Set<String> = Set::new();
        for part in s.split('\0') {
            if let Some(r) = part.strip_prefix("Work/Actor/").and_then(|r| r.strip_suffix(".engine__actor__ActorParam.gyml")) {
                out.insert(r.to_string());
            } else if holder && part.starts_with("Enemy_") && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                out.insert(part.to_string());
            }
        }
        out
    }

    #[test]
    fn spawns_lists_every_child_pack_a_placeable_kind_names() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack/Actor").is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let mut checked: usize = 0;
        let mut found: usize = 0;
        for k in d.placeable() {
            let real: &str = if rf.has(&format!("Pack/Actor/{}.pack.zs", k.id)).unwrap() { k.id.as_str() } else { k.base.as_deref().unwrap_or(k.id.as_str()) };
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&format!("Pack/Actor/{real}.pack.zs")).unwrap()).unwrap();
            let own: Set<String> = es.iter().find(|e| e.name == format!("Actor/{real}.engine__actor__ActorParam.bgyml")).map(|e| refs(&e.data, false)).unwrap_or_default();
            let mut kids: Set<String> = Set::new();
            for e in es.iter().filter(|e| e.name.contains("ActorHolderParam") || e.name.contains("ShooterParam") || e.name.contains("KeeseParam")) {
                kids.extend(refs(&e.data, e.name.contains("ActorHolderParam")));
            }
            kids.retain(|c| c != real && c != &k.id && !own.contains(c) && !c.starts_with("Weapon_") && rf.has(&format!("Pack/Actor/{c}.pack.zs")).unwrap());
            let have: Vec<&str> = loads(&k.id);
            let miss: Vec<&String> = kids.iter().filter(|c| !have.contains(&c.as_str())).collect();
            println!("SPAWNS {} ({real}): {kids:?}", k.id);
            assert!(miss.is_empty(), "{} spawns {miss:?}, not in SPAWNS", k.id);
            checked += 1;
            found += kids.len();
        }
        println!("SPAWNS checked {checked} placeable kinds, {found} child packs");
        assert!(checked > 40 && found > 10);
    }
}
