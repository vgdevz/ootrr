use std::collections::{BTreeMap as Tree, HashMap as Map, HashSet as Set};

use crate::enemy_rando::data::{Data as Dt, Gate as Gt, Opens as Op};
use crate::enemy_rando::plan::{present as pr, Add as Ad, Pick as Pk};
use crate::enemy_souls::souls::{FLAG_PREFIX as FP, SOULS as SL};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    SettingOff,
    UntracedGate,
    NoSoul,
    KindExempt,
    PlacementExempt,
}

impl Why {
    pub fn name(self) -> &'static str {
        match self {
            Why::SettingOff => "setting off",
            Why::UntracedGate => "watched by an untraced gate",
            Why::NoSoul => "final kind has no soul",
            Why::KindExempt => "kind exempt",
            Why::PlacementExempt => "placement exempt",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Bound(String),
    Unbound(Why),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub kind: String,
    pub verdict: Verdict,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub bound: usize,
    pub unbound: Tree<Why, usize>,
    pub per: Tree<String, usize>,
    pub multi: usize,
}

fn untraced(o: &Option<Op>) -> bool {
    o.as_ref().is_none_or(|o| o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())
}

fn watched_untraced(d: &Dt) -> Set<&str> {
    d.gates.values().filter(|g: &&Gt| g.is_gate && untraced(&g.opens)).flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).collect()
}

fn judge_mode(d: &Dt, mode: crate::enemy_souls::Mode, id: &str, map: &str, kind: &str, loose: &Set<&str>) -> Verdict {
    if !mode.on() {
        return Verdict::Unbound(Why::SettingOff);
    }
    if loose.contains(id) {
        return Verdict::Unbound(Why::UntracedGate);
    }
    let Some(k) = d.kind(kind) else {
        return Verdict::Unbound(Why::NoSoul);
    };
    let Some(soul) = k.soul.as_ref() else {
        return Verdict::Unbound(Why::NoSoul);
    };
    if k.soul_exempt {
        return Verdict::Unbound(Why::KindExempt);
    }
    if d.placement(id).is_some_and(|p| p.soul_exempt) {
        return Verdict::Unbound(Why::PlacementExempt);
    }
    if mode.regional() {
        return match crate::enemy_souls::souls::region_for_map(map).and_then(|b| b.flag.strip_prefix(FP)) {
            Some(s) => Verdict::Bound(s.to_string()),
            None => Verdict::Unbound(Why::NoSoul),
        };
    }
    Verdict::Bound(soul.clone())
}

pub fn bound(d: &Dt, on: bool, picks: &[Pk], extras: &[Ad]) -> Vec<Row> {
    let mode: crate::enemy_souls::Mode = if on { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    bound_mode(d, mode, picks, extras)
}

pub fn bound_mode(d: &Dt, mode: crate::enemy_souls::Mode, picks: &[Pk], extras: &[Ad]) -> Vec<Row> {
    let by: Map<&str, &str> = picks.iter().map(|p| (p.id.as_str(), p.to.as_str())).collect();
    let loose: Set<&str> = watched_untraced(d);
    let mut out: Vec<Row> = Vec::new();
    for (_, p) in pr(d) {
        let kind: &str = by.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str());
        out.push(Row { id: p.id.clone(), kind: kind.to_string(), verdict: judge_mode(d, mode, &p.id, &p.map, kind, &loose) });
    }
    for a in extras {
        out.push(Row { id: a.id.clone(), kind: a.kind.clone(), verdict: judge_mode(d, mode, &a.id, &a.map, &a.kind, &loose) });
    }
    out
}

pub fn counts(rows: &[Row]) -> Counts {
    let mut c: Counts = Counts::default();
    for r in rows {
        match &r.verdict {
            Verdict::Bound(s) => {
                c.bound += 1;
                *c.per.entry(s.clone()).or_insert(0) += 1;
            }
            Verdict::Unbound(w) => *c.unbound.entry(*w).or_insert(0) += 1,
        }
    }
    c
}

pub fn multi(d: &Dt, rows: &[Row]) -> usize {
    let by: Map<&str, &str> = rows
        .iter()
        .filter_map(|r| match &r.verdict {
            Verdict::Bound(s) => Some((r.id.as_str(), s.as_str())),
            Verdict::Unbound(_) => None,
        })
        .collect();
    d.gates
        .values()
        .filter(|g: &&Gt| g.is_gate && !untraced(&g.opens))
        .filter(|g| crate::slice::enemy_rules::watched(d, g).iter().filter_map(|w| by.get(w.as_str())).collect::<Set<&&str>>().len() >= 2)
        .count()
}

pub fn report(c: &Counts) -> String {
    let mut s: String = format!("Soul-bound: {}", c.bound);
    for (w, n) in &c.unbound {
        s.push_str(&format!(", unbound ({}): {n}", w.name()));
    }
    s
}

pub fn full(c: &Counts) -> String {
    let held: Vec<String> = SL
        .iter()
        .map(|b| {
            let key: &str = b.flag.strip_prefix(FP).unwrap_or(b.flag);
            format!("{} {}", key.replace('_', " "), c.per.get(key).copied().unwrap_or(0))
        })
        .collect();
    format!("{} souls, enemies held back per soul: {}; gates that need two or more souls: {}; {}", SL.len(), held.join(", "), c.multi, report(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::{data as dd, Kind as Kd, Scope as Sc, Source as So};

    const KIND: &str = r#"{"name": "K", "type": "ordinary", "source": "vanilla", "base": null, "family": "K", "soul": SOUL, "can_kill": null, "dies_by_sword": null, "dies_by_bomb": null, "dies_by_boomerang": null, "dies_by_stick": null, "dies_by_slingshot": null, "dies_by_hammer": null, "dies_by_dins_fire": null, "dies_by_hookshot": null, "dies_by_shield": null, "dies_by_bow": null, "dies_by_fire_arrows": null, "movement": "walks", "anchors": ["floor"], "body": null, "scale": null, "needs": {"clear_radius": 1.0, "headroom": 2.0}, "enters_voids": null, "spawns_alone": true, "companions": [], "max_per_room": null, "drops": null, "outputs": null, "can_be_randomly_placed": true, "can_be_hand_placed": true EX}"#;
    const PLACE: &str = r#"{"id": "ID", "hash": "1", "source": "vanilla", "origin": "vanilla", "setting": null, "shuffle": true, "map": "M", "room": null, "age": "both", "kind": "KIND", "scale": null, "scope": "enemy", "pos": [0, 0, 0], "rot_y": 0, "spot": null, "drop": {"location": null}, "can_be_swapped": true EX}"#;
    const EXEMPT: &str = r#", "soul_exempt": true, "soul_exempt_reason": "why""#;

    fn kinds() -> String {
        let a: String = KIND.replace("SOUL", "\"Keese\"").replace("EX", "");
        let b: String = KIND.replace("SOUL", "\"Anubis\"").replace("EX", EXEMPT);
        let c: String = KIND.replace("SOUL", "null").replace("EX", "");
        format!("{{\"A\": {a}, \"B\": {b}, \"C\": {c}}}")
    }

    fn place(id: &str, kind: &str, ex: bool) -> String {
        PLACE.replace("ID", id).replace("KIND", kind).replace("EX", if ex { EXEMPT } else { "" })
    }

    fn gate(id: &str, opens: &str, watches: &[&str]) -> String {
        let w: Vec<String> = watches.iter().map(|p| format!("{{\"placement\": \"{p}\", \"reads\": [], \"counted\": true}}")).collect();
        format!("\"{id}\": {{\"map\": \"M\", \"room\": null, \"module\": null, \"timed\": false, \"opens\": {opens}, \"watches\": [{}], \"requires\": null, \"is_gate\": true, \"not_a_gate_reason\": null, \"guards_can_be_swapped\": true, \"guards_cannot_be_swapped_reason\": null}}", w.join(", "))
    }

    const TRACED: &str = r#"{"locations": ["L"], "exits": [], "entries": []}"#;
    const EMPTY: &str = r#"{"locations": [], "exits": [], "entries": []}"#;

    fn planted() -> Dt {
        let ps: Vec<String> = vec![place("a1", "A", false), place("a2", "A", true), place("b1", "B", false), place("c1", "C", false), place("a3", "A", false), place("a4", "A", false), place("a5", "A", false)];
        let gs: String = format!("{{{}, {}, {}}}", gate("g1", "null", &["a3"]), gate("g2", EMPTY, &["a4"]), gate("g3", TRACED, &["a5"]));
        Dt::parse(&kinds(), &format!("[{}]", ps.join(", ")), &gs).unwrap()
    }

    fn pick(id: &str, to: &str) -> Pk {
        Pk { id: id.to_string(), map: "M".to_string(), hash: 1, from: "A".to_string(), to: to.to_string() }
    }

    fn of<'a>(r: &'a [Row], id: &str) -> &'a Verdict {
        &r.iter().find(|x| x.id == id).unwrap().verdict
    }

    #[test]
    fn setting_off_every_placement_is_unbound_on_planted_data() {
        let d: Dt = planted();
        let r: Vec<Row> = bound(&d, false, &[], &[]);
        assert_eq!(r.len(), 7);
        assert!(r.iter().all(|x| x.verdict == Verdict::Unbound(Why::SettingOff)));
        assert_eq!(counts(&r).unbound.get(&Why::SettingOff), Some(&7));
    }

    #[test]
    fn setting_off_every_placement_is_unbound_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let r: Vec<Row> = bound(d, false, &[], &[]);
        assert_eq!(r.len(), pr(d).count());
        assert!(r.iter().all(|x| x.verdict == Verdict::Unbound(Why::SettingOff)));
    }

    #[test]
    fn a_placement_under_an_untraced_gate_is_unbound_with_that_reason_whatever_its_kind_on_planted_data() {
        let d: Dt = planted();
        for k in ["A", "B", "C"] {
            let r: Vec<Row> = bound(&d, true, &[pick("a3", k), pick("a4", k)], &[]);
            assert_eq!(of(&r, "a3"), &Verdict::Unbound(Why::UntracedGate), "{k}");
            assert_eq!(of(&r, "a4"), &Verdict::Unbound(Why::UntracedGate), "{k}");
        }
        let r: Vec<Row> = bound(&d, true, &[], &[]);
        assert_eq!(of(&r, "a5"), &Verdict::Bound("Keese".to_string()));
    }

    #[test]
    fn a_placement_under_an_untraced_gate_is_unbound_with_that_reason_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let r: Vec<Row> = bound(d, true, &[], &[]);
        let mut seen: usize = 0;
        for g in d.gates.values().filter(|g| g.is_gate && untraced(&g.opens)) {
            for w in &g.watches {
                if let Some(x) = r.iter().find(|x| x.id == w.placement) {
                    assert_eq!(x.verdict, Verdict::Unbound(Why::UntracedGate), "{} under {}", x.id, g.id);
                    seen += 1;
                }
            }
        }
        println!("BOUND untraced-gate placements checked: {seen}");
        for x in &r {
            if let Verdict::Bound(_) = x.verdict {
                assert!(!watched_untraced(d).contains(x.id.as_str()), "{}", x.id);
            }
        }
    }

    #[test]
    fn a_swapped_placement_takes_the_soul_of_its_final_kind_and_an_exempt_or_soulless_kind_unbinds_it_on_planted_data() {
        let d: Dt = planted();
        let r: Vec<Row> = bound(&d, true, &[pick("a1", "B"), pick("c1", "A")], &[]);
        assert_eq!(of(&r, "a1"), &Verdict::Unbound(Why::KindExempt));
        assert_eq!(of(&r, "c1"), &Verdict::Bound("Keese".to_string()));
        assert_eq!(of(&r, "b1"), &Verdict::Unbound(Why::KindExempt));
        let r: Vec<Row> = bound(&d, true, &[pick("a1", "C")], &[]);
        assert_eq!(of(&r, "a1"), &Verdict::Unbound(Why::NoSoul));
        let r: Vec<Row> = bound(&d, true, &[], &[]);
        assert_eq!(of(&r, "a1"), &Verdict::Bound("Keese".to_string()));
        assert_eq!(of(&r, "a2"), &Verdict::Unbound(Why::PlacementExempt));
        assert_eq!(of(&r, "c1"), &Verdict::Unbound(Why::NoSoul));
        assert_eq!(r.iter().find(|x| x.id == "a1").unwrap().kind, "A");
    }

    #[test]
    fn a_swapped_placement_takes_the_soul_of_its_final_kind_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let souled: Vec<&str> = d.kinds.values().filter(|k| k.soul.is_some() && !k.soul_exempt).map(|k| k.id.as_str()).collect();
        let soulless: Vec<&str> = d.kinds.values().filter(|k| k.soul.is_none()).map(|k| k.id.as_str()).collect();
        let exempt: Vec<&str> = d.kinds.values().filter(|k| k.soul.is_some() && k.soul_exempt).map(|k| k.id.as_str()).collect();
        let loose: Set<&str> = watched_untraced(d);
        let free: Vec<&str> = pr(d).map(|x| x.1).filter(|p| !p.soul_exempt && !loose.contains(p.id.as_str())).map(|p| p.id.as_str()).collect();
        assert!(!souled.is_empty() && !soulless.is_empty() && !free.is_empty());
        let mut picks: Vec<Pk> = Vec::new();
        for (i, id) in free.iter().enumerate() {
            picks.push(pick(id, souled[i % souled.len()]));
        }
        let r: Vec<Row> = bound(d, true, &picks, &[]);
        for (x, p) in free.iter().zip(&picks) {
            let k: &Kd = d.kind(&p.to).unwrap();
            assert_eq!(of(&r, x), &Verdict::Bound(k.soul.clone().unwrap()), "{x}");
        }
        for to in &soulless {
            let p: Vec<Pk> = free.iter().map(|id| pick(id, to)).collect();
            assert!(bound(d, true, &p, &[]).iter().filter(|x| free.contains(&x.id.as_str())).all(|x| x.verdict == Verdict::Unbound(Why::NoSoul)));
        }
        for to in &exempt {
            let p: Vec<Pk> = free.iter().map(|id| pick(id, to)).collect();
            assert!(bound(d, true, &p, &[]).iter().filter(|x| free.contains(&x.id.as_str())).all(|x| x.verdict == Verdict::Unbound(Why::KindExempt)));
        }
    }

    fn add(id: &str, kind: &str) -> Ad {
        Ad { id: id.to_string(), map: "M".to_string(), age: crate::enemy_rando::data::Age::Both, room: None, kind: kind.to_string(), pos: [0.0; 3], rot_y: 0.0, scale: None, behavior: None }
    }

    #[test]
    fn extra_placements_follow_the_same_rule_on_planted_data() {
        let d: Dt = planted();
        let e: Vec<Ad> = vec![add("a1", "A"), add("a2", "A"), add("b1", "B"), add("c1", "C"), add("a3", "A")];
        let n: usize = pr(&d).count();
        let r: Vec<Row> = bound(&d, true, &[], &e);
        assert_eq!(r.len(), n + 5);
        let x: &[Row] = &r[n..];
        assert_eq!(x[0].verdict, Verdict::Bound("Keese".to_string()));
        assert_eq!(x[1].verdict, Verdict::Unbound(Why::PlacementExempt));
        assert_eq!(x[2].verdict, Verdict::Unbound(Why::KindExempt));
        assert_eq!(x[3].verdict, Verdict::Unbound(Why::NoSoul));
        assert_eq!(x[4].verdict, Verdict::Unbound(Why::UntracedGate));
        assert!(bound(&d, false, &[], &e).iter().all(|x| x.verdict == Verdict::Unbound(Why::SettingOff)));
    }

    #[test]
    fn extra_placements_follow_the_same_rule_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let ex: Vec<&crate::enemy_rando::data::Placement> = d.placements.iter().filter(|p| p.source == So::Extra && p.scope == Sc::Enemy).collect();
        assert!(!ex.is_empty());
        let e: Vec<Ad> = ex.iter().map(|p| add(&p.id, &p.kind)).collect();
        let n: usize = pr(d).count();
        let r: Vec<Row> = bound(d, true, &[], &e);
        let loose: Set<&str> = watched_untraced(d);
        for (p, x) in ex.iter().zip(&r[n..]) {
            let k: &Kd = d.kind(&p.kind).unwrap();
            let want: Verdict = if loose.contains(p.id.as_str()) {
                Verdict::Unbound(Why::UntracedGate)
            } else if k.soul.is_none() {
                Verdict::Unbound(Why::NoSoul)
            } else if k.soul_exempt {
                Verdict::Unbound(Why::KindExempt)
            } else if p.soul_exempt {
                Verdict::Unbound(Why::PlacementExempt)
            } else {
                Verdict::Bound(k.soul.clone().unwrap())
            };
            assert_eq!(x.verdict, want, "{}", p.id);
        }
    }

    #[test]
    fn the_twelve_dodongos_cavern_baby_dodongos_are_bound_to_the_baby_dodongo_soul_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let ids: [&str; 12] = ["4026b4a43972904d", "7a38748fd4ede9d8", "7e320e65f893f206", "985fce60c2b8bfeb", "d3b3120cc09dd8f0", "fb04412dd4d4f860", "79a3d47df0c12d6d", "c5e562732d66a59f", "ea38eee5665401e4", "4d70b2027583f2be", "a27d8900273c5c66", "d9f4017f14b6faa1"];
        let r: Vec<Row> = bound(d, true, &[], &[]);
        for id in ids {
            let p: &crate::enemy_rando::data::Placement = d.placement(id).unwrap();
            assert_eq!(p.kind, "Enemy_BabyDodongo", "{id}");
            assert_eq!(p.map, "DodongoCavern", "{id}");
            assert!(!p.soul_exempt, "{id}");
            assert_eq!(of(&r, id), &Verdict::Bound("Dodongo".to_string()), "{id}");
        }
        let n: usize = d.placements.iter().filter(|p| p.kind == "Enemy_BabyDodongo" && p.map == "DodongoCavern" && p.source == So::Vanilla).count();
        assert_eq!(n, 12);
    }

    #[test]
    fn a_traced_gate_over_two_souls_is_counted_and_one_over_a_single_soul_or_untraced_is_not_on_planted_data() {
        let a: String = KIND.replace("SOUL", "\"Keese\"").replace("EX", "");
        let d2: String = KIND.replace("SOUL", "\"Armos\"").replace("EX", "");
        let ks: String = format!("{{\"A\": {a}, \"D\": {d2}}}");
        let ps: Vec<String> = vec![place("p1", "A", false), place("p2", "D", false), place("p3", "A", false), place("p4", "A", false), place("p5", "D", false), place("p6", "D", false), place("p7", "A", false), place("p8", "D", false)];
        let gs: String = format!(
            "{{{}, {}, {}, {}}}",
            gate("one", TRACED, &["p1", "p2"]),
            gate("same", TRACED, &["p3", "p4"]),
            gate("loose", EMPTY, &["p7", "p8"]),
            gate("both", TRACED, &["p3", "p5", "p6"])
        );
        let d: Dt = Dt::parse(&ks, &format!("[{}]", ps.join(", ")), &gs).unwrap();
        let r: Vec<Row> = bound(&d, true, &[], &[]);
        assert_eq!(multi(&d, &r), 2);
        assert_eq!(multi(&d, &bound(&d, false, &[], &[])), 0);
        let c: Counts = counts(&r);
        assert_eq!(c.per.get("Keese"), Some(&3));
        assert_eq!(c.per.get("Armos"), Some(&3));
        assert_eq!(c.unbound.get(&Why::UntracedGate), Some(&2));
        assert_eq!(c.per.values().sum::<usize>(), c.bound);
    }

    #[test]
    fn the_full_report_names_all_39_souls_with_their_counts_and_the_gates_needing_two_or_more_on_the_real_data() {
        let d: &Dt = dd().unwrap();
        let r: Vec<Row> = bound(d, true, &[], &[]);
        let mut c: Counts = counts(&r);
        c.multi = multi(d, &r);
        let t: String = full(&c);
        assert!(t.starts_with("39 souls, enemies held back per soul: "), "{t}");
        for b in SL.iter() {
            let key: &str = b.flag.strip_prefix(FP).unwrap();
            assert!(t.contains(&format!("{} {}", key.replace('_', " "), c.per.get(key).copied().unwrap_or(0))), "{key}");
        }
        assert!(c.per.len() <= 39);
        assert_eq!(c.per.values().sum::<usize>(), c.bound);
        assert!(c.multi >= 1, "{}", c.multi);
        assert!(t.contains(&format!("gates that need two or more souls: {}", c.multi)));
        assert!(t.ends_with(&report(&c)));
        println!("FULL REPORT {t}");
    }

    #[test]
    fn the_counts_add_up_and_the_report_names_each_reason_on_planted_and_real_data() {
        let d: Dt = planted();
        let r: Vec<Row> = bound(&d, true, &[], &[]);
        let c: Counts = counts(&r);
        assert_eq!(c.bound, 2);
        assert_eq!(c.unbound.get(&Why::UntracedGate), Some(&2));
        assert_eq!(c.unbound.get(&Why::NoSoul), Some(&1));
        assert_eq!(c.unbound.get(&Why::KindExempt), Some(&1));
        assert_eq!(c.unbound.get(&Why::PlacementExempt), Some(&1));
        assert_eq!(c.bound + c.unbound.values().sum::<usize>(), r.len());
        assert!(report(&c).contains("unbound (watched by an untraced gate): 2"));
        let real: &Dt = dd().unwrap();
        let rr: Vec<Row> = bound(real, true, &[], &[]);
        let rc: Counts = counts(&rr);
        assert_eq!(rc.bound + rc.unbound.values().sum::<usize>(), rr.len());
        println!("BOUND vanilla, setting on: {}", report(&rc));
        println!("BOUND rows {}", rr.len());
    }
}
