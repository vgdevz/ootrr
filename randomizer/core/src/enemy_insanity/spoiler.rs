use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as Map};
use std::fmt::Write as Wr;

use crate::enemy_rando::data::{Data as Ed, Placement as Pl};
use crate::enemy_rando::plan::Pick as Pk;
use crate::enemy_insanity::apply::members;
use crate::enemy_insanity::pick::add;
use crate::slice::support::Mode;
use crate::world::{LocId, Placement, World};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub kinds: Vec<String>,
}

fn kinds_of(ms: &[&Pl], by: &Map<&str, &str>) -> Vec<String> {
    let mut kinds: Vec<String> = Vec::new();
    for m in ms {
        let k: &str = by.get(m.id.as_str()).copied().unwrap_or(m.kind.as_str());
        if !kinds.iter().any(|x| x == k) {
            kinds.push(k.to_string());
        }
    }
    kinds
}

pub fn checks(d: &Ed, counted: &[&Pl], picks: &[Pk]) -> Vec<Check> {
    let by: Map<&str, &str> = picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
    let mut out: Vec<Check> = Vec::with_capacity(counted.len());
    for p in counted {
        let Some(name) = p.drop.as_deref() else {
            continue;
        };
        out.push(Check { name: name.to_string(), kinds: kinds_of(&members(d, p), &by) });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn section(w: &World, free: &[LocId], got: &Placement, cs: &[Check]) -> String {
    let open: BS<LocId> = free.iter().copied().collect();
    let mut lines: Vec<String> = Vec::with_capacity(cs.len());
    for c in cs {
        let Some(l) = w.loc(&c.name) else {
            continue;
        };
        let Some(i) = got.get(l).filter(|_| open.contains(&l)) else {
            continue;
        };
        lines.push(format!("  {}: {} ({})", c.name, crate::spoiler::shown(&w.items.names[i]), c.kinds.join(" or ")));
    }
    let mut out: String = String::new();
    if lines.is_empty() {
        return out;
    }
    let _ = writeln!(out, "Enemies, {}", lines.len());
    for x in lines {
        let _ = writeln!(out, "{x}");
    }
    out
}

pub fn text(d: &Ed, w: &World, m: Mode, picks: &[Pk], free: &[LocId], got: &Placement) -> String {
    let mut left: BM<String, usize> = BM::new();
    let counted: Vec<&Pl> = add(d, w, m, &mut left).1;
    section(w, free, got, &checks(d, &counted, picks))
}

pub fn notes(d: &Ed, w: &World, m: Mode) -> Vec<String> {
    let mut out: Vec<String> = crate::enemy_insanity::plan::notes(m);
    if m == Mode::Off {
        return out;
    }
    let mut left: BM<String, usize> = BM::new();
    let (seen, counted): (usize, Vec<&Pl>) = add(d, w, m, &mut left);
    let mut line: String = format!("Enemy items: {} of {seen} enemy placements hold a shuffled item.", counted.len());
    if !left.is_empty() {
        let why: Vec<String> = left.iter().map(|(r, n)| format!("{n} {r}")).collect();
        let _ = write!(line, " Left out: {}.", why.join(", "));
    }
    out.push(line);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::enemy_insanity::apply::tests::{built, proven};
    use crate::slice::data::Data as SliceData;
    use crate::slice::logic::world;

    fn lines(t: &str) -> Vec<&str> {
        t.lines().filter(|l| l.starts_with("  ")).collect()
    }

    #[test]
    fn at_all_each_counted_location_has_one_line_and_off_has_none() {
        let d: Ed = proven();
        let (w, picks, names): (World, Vec<Pk>, Vec<String>) = built(&d, "spoiler-1");
        let rupee: usize = w.item("Rupees (5)").unwrap();
        let mut got: Placement = Placement::new(w.locs.len());
        let free: Vec<LocId> = names.iter().map(|n| w.loc(n).unwrap()).collect();
        for l in &free {
            got.put(*l, rupee);
        }
        let t: String = text(&d, &w, Mode::All, &picks, &free, &got);
        let rows: Vec<&str> = lines(&t);
        assert!(names.len() > 100, "{}", names.len());
        assert_eq!(rows.len(), names.len());
        assert_eq!(t.lines().next().unwrap(), format!("Enemies, {}", names.len()));
        let seen: BS<&str> = rows.iter().map(|r| r.trim_start().split(':').next().unwrap()).collect();
        assert_eq!(seen, names.iter().map(|n| n.as_str()).collect::<BS<&str>>());
        let by: Map<&str, &str> = picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
        let mut changed: usize = 0;
        for p in d.placements.iter().filter(|p| p.drop.is_some() && names.contains(p.drop.as_ref().unwrap())) {
            let kind: &str = by.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str());
            let row: &&str = rows.iter().find(|r| r.starts_with(&format!("  {}: ", p.drop.as_ref().unwrap()))).unwrap();
            assert!(row.ends_with(')') && row.contains(&format!("({kind}")) || row.contains(&format!(" or {kind})")), "{row} {kind}");
            changed += usize::from(kind != p.kind);
        }
        assert!(changed > 0);
        println!("{} spoiler lines for {} counted locations, first: {}, {changed} placements show a kind other than the vanilla one", rows.len(), names.len(), rows[0]);
        assert_eq!(text(&d, &w, Mode::Off, &picks, &free, &got), "");
        let plain: World = world(&SliceData::load().unwrap()).unwrap();
        let none: Placement = Placement::new(plain.locs.len());
        assert_eq!(text(crate::enemy_rando::data::data().unwrap(), &plain, Mode::All, &[], &[], &none), "");
    }

    #[test]
    fn a_location_that_holds_nothing_or_is_not_free_has_no_line() {
        let d: Ed = proven();
        let (w, picks, names): (World, Vec<Pk>, Vec<String>) = built(&d, "spoiler-2");
        let rupee: usize = w.item("Rupees (5)").unwrap();
        let free: Vec<LocId> = names.iter().map(|n| w.loc(n).unwrap()).collect();
        let mut got: Placement = Placement::new(w.locs.len());
        got.put(free[0], rupee);
        got.put(free[1], rupee);
        let t: String = text(&d, &w, Mode::All, &picks, &free[..1], &got);
        assert_eq!(lines(&t).len(), 1);
        assert!(t.starts_with("Enemies, 1\n"));
        assert_eq!(text(&d, &w, Mode::All, &picks, &free, &Placement::new(w.locs.len())), "");
    }

    #[test]
    fn a_pair_is_one_line_with_the_kind_of_each_age() {
        let d: Ed = proven();
        let child: &Pl = d.placements.iter().find(|p| p.drop.is_some() && p.region.is_some()).unwrap();
        let mut adult: Pl = child.clone();
        adult.id = format!("{}/twin", child.id);
        let other: &str = d.kinds.values().find(|k| k.id != child.kind && k.can_kill.is_some()).map(|k| k.id.as_str()).unwrap();
        let by: Map<&str, &str> = [(adult.id.as_str(), other)].into_iter().collect();
        assert_eq!(kinds_of(&[child, &adult], &by), vec![child.kind.clone(), other.to_string()]);
        assert_eq!(kinds_of(&[child, &adult], &Map::new()), vec![child.kind.clone()]);
        assert_eq!(kinds_of(&[child], &by), vec![child.kind.clone()]);
        let c: Vec<Check> = checks(&d, &[child], &[]);
        assert_eq!(c, vec![Check { name: child.drop.clone().unwrap(), kinds: vec![child.kind.clone()] }]);
    }

    #[test]
    fn the_report_counts_what_was_listed_and_why_the_rest_was_left_out() {
        let d: Ed = proven();
        let (w, _, names): (World, Vec<Pk>, Vec<String>) = built(&d, "spoiler-3");
        assert!(notes(&d, &w, Mode::Off).is_empty());
        let n: Vec<String> = notes(&d, &w, Mode::All);
        assert_eq!(n.len(), 2);
        assert!(n[1].starts_with(&format!("Enemy items: {} of ", names.len())), "{}", n[1]);
        let dun: Vec<String> = notes(&d, &w, Mode::Dungeons);
        let ove: Vec<String> = notes(&d, &w, Mode::Overworld);
        assert!(dun[1].contains("its shuffle setting is dungeons only") && ove[1].contains("its shuffle setting is overworld only") && ove[1].contains(crate::enemy_insanity::gone::STEERED), "{} {}", dun[1], ove[1]);
        let rd: &Ed = crate::enemy_rando::data::data().unwrap();
        let real: Vec<String> = notes(rd, &w, Mode::All);
        let rc: usize = add(rd, &w, Mode::All, &mut BM::new()).1.len();
        assert!(rc > 0 && real[1].starts_with(&format!("Enemy items: {rc} of ")) && real[1].contains("Left out:"), "{}", real[1]);
        println!("{}\n{}\n{}\n{}", n[1], dun[1], ove[1], real[1]);
    }
}
