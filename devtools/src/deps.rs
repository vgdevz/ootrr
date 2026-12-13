use std::collections::BTreeMap as BM;
use std::collections::BTreeSet as BS;

use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::logic_items::ItemId;
use ootrr_core::rule_ast::{Ast, Bop, Cmp};
use ootrr_core::rules::{DAMPE, DAY, Node as Rn, Rule};
use ootrr_core::slice::generate::Prep;
use ootrr_core::spoiler::{shown, unshown};
use ootrr_core::world::{LocId, RegionId, World};

use crate::seeds::{Chosen, plain};
use crate::words::Words;

pub const SEP: &str = " > ";
pub const RACE: &str = "a race seed's items are not shown, so what a requirement depends on is not shown either";
const NOTHING: &str = "nothing is needed";

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub r: String,
    pub kind: &'static str,
    pub label: String,
    pub also: String,
    pub above: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    All(Vec<Need>),
    One(Vec<Need>),
    Of(u32, Vec<Need>),
    Via(String, Box<Need>),
    Said(String),
    Go(Link),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub r: String,
    pub kind: &'static str,
    pub label: String,
    pub also: String,
    pub note: String,
    pub need: Need,
}

struct Ctx<'a> {
    p: &'a Prep,
    w: &'a World,
    words: &'a Words,
    c: &'a Chosen,
    ev: BS<ItemId>,
    at: String,
    path: Vec<&'a str>,
}

fn cmp_word(c: Cmp) -> &'static str {
    match c {
        Cmp::Eq => "is",
        Cmp::Ne => "is not",
        Cmp::Lt => "is below",
        Cmp::Le => "is at most",
        Cmp::Gt => "is above",
        Cmp::Ge => "is at least",
        Cmp::In => "is one of",
        Cmp::NotIn => "is none of",
    }
}

fn bop_word(b: Bop) -> &'static str {
    match b {
        Bop::Add => "+",
        Bop::Sub => "-",
        Bop::Mul => "*",
        Bop::Div => "/",
        Bop::Floor => "//",
        Bop::Rem => "%",
    }
}

fn is_nothing(n: &Need) -> bool {
    matches!(n, Need::Said(s) if s == NOTHING)
}

fn all(v: Vec<Need>) -> Need {
    let mut out: Vec<Need> = Vec::new();
    for n in v {
        match n {
            Need::All(x) => out.extend(x),
            n if is_nothing(&n) => {}
            n => out.push(n),
        }
    }
    match out.len() {
        0 => Need::Said(NOTHING.to_string()),
        1 => out.remove(0),
        _ => Need::All(out),
    }
}

fn one(v: Vec<Need>) -> Need {
    let mut out: Vec<Need> = Vec::new();
    for n in v {
        match n {
            Need::One(x) => out.extend(x),
            n => out.push(n),
        }
    }
    if out.len() == 1 { out.remove(0) } else { Need::One(out) }
}

pub fn seg(kind: &str, name: &str) -> String {
    format!("{kind}:{name}")
}

fn tod(f: u8) -> &'static str {
    match f {
        DAY => "daytime",
        DAMPE => "Dampe's time of night",
        _ => "some time of day",
    }
}

impl<'a> Ctx<'a> {
    fn name(&self, i: ItemId) -> &'a str {
        &self.w.items.names[i]
    }

    fn also(&self, i: ItemId, k: u32) -> String {
        let esc: String = ootrr_core::logic_items::escape(self.name(i));
        let want: Ast = if k == 1 { Ast::Name(esc) } else { Ast::Tuple(vec![Ast::Name(esc), Ast::Int(k as i64)]) };
        self.words.helpers.iter().find(|(n, h)| h.params.is_empty() && !n.starts_with('_') && h.body == want).map(|(n, _)| n.replace('_', " ")).unwrap_or_default()
    }

    fn go(&self, kind: &'static str, name: &str, label: &str, also: String) -> Need {
        let s: String = seg(kind, name);
        let above: bool = self.path.iter().any(|p| *p == s);
        Need::Go(Link { r: format!("{}{SEP}{s}", self.at), kind, label: label.to_string(), also, above })
    }

    fn region(&self, r: RegionId) -> Need {
        let n: &str = &self.w.regions[r].name;
        self.go("region", n, n, String::new())
    }

    fn item(&self, i: ItemId, k: u32) -> Need {
        let n: &str = self.name(i);
        if self.ev.contains(&i) {
            return self.go("event", n, n, String::new());
        }
        let label: String = if k > 1 { format!("{k} x {}", shown(n)) } else { shown(n).to_string() };
        self.go("item", &format!("{n}#{k}"), &label, self.also(i, k))
    }

    fn text(&self, n: &Rn) -> String {
        let each = |v: &[Rn], j: &str| v.iter().map(|x| self.text(x)).collect::<Vec<String>>().join(j);
        let items = |v: &[ItemId]| v.iter().map(|i| shown(self.name(*i)).to_string()).collect::<Vec<String>>().join(", ");
        match n {
            Rn::Const(v) => format!("{v:?}"),
            Rn::Has(i, k) => format!("{k} x {}", shown(self.name(*i))),
            Rn::Any(v) => format!("any of {}", items(v)),
            Rn::All(v) => format!("all of {}", items(v)),
            Rn::Item(i) => format!("how many {} you have", shown(self.name(*i))),
            Rn::Distinct(v) => format!("how many different of {}", items(v)),
            Rn::Age => "Link's age".to_string(),
            Rn::AgeIs(a) => format!("as {}", a.name()),
            Rn::Tod(f, _) => format!("at {}", tod(*f)),
            Rn::Not(x) => format!("not ({})", self.text(x)),
            Rn::Neg(x) => format!("-({})", self.text(x)),
            Rn::And(v) => format!("({})", each(v, " and ")),
            Rn::Or(v) => format!("({})", each(v, " or ")),
            Rn::Cmp(o, a, b) => format!("{} {} {}", self.text(a), cmp_word(*o), self.text(b)),
            Rn::Bin(o, a, b) => format!("({} {} {})", self.text(a), bop_word(*o), self.text(b)),
            Rn::If(c, y, f) => format!("({} if {} else {})", self.text(y), self.text(c), self.text(f)),
            Rn::List(v) => format!("[{}]", each(v, ", ")),
        }
    }

    fn rule(&self, n: &Rn) -> Need {
        match n {
            Rn::Const(v) if v.truthy() => Need::Said(NOTHING.to_string()),
            Rn::Const(_) => Need::Said("never".to_string()),
            Rn::Has(i, k) => self.item(*i, *k),
            Rn::Any(v) => one(v.iter().map(|i| self.item(*i, 1)).collect()),
            Rn::All(v) => all(v.iter().map(|i| self.item(*i, 1)).collect()),
            Rn::AgeIs(a) => Need::Said(format!("as {}", a.name())),
            Rn::Tod(f, _) => Need::Said(format!("at {}", tod(*f))),
            Rn::And(v) => all(v.iter().map(|x| self.rule(x)).collect()),
            Rn::Or(v) => one(v.iter().map(|x| self.rule(x)).collect()),
            n => Need::Said(self.text(n)),
        }
    }

    fn after(&self, region: RegionId, rule: &Rule) -> Need {
        all(vec![self.region(region), self.rule(&rule.node)])
    }

    fn check(&self, name: &str) -> Res<Need> {
        let ls: Vec<LocId> = (0..self.w.locs.len()).filter(|l| self.w.locs[*l].event.is_none() && plain(&self.w.locs[*l].name) == name).collect();
        let mut out: Vec<Need> = Vec::new();
        for l in &ls {
            let x: &ootrr_core::world::Loc = &self.w.locs[*l];
            out.push(Need::Via(self.w.regions[x.region].name.clone(), Box::new(self.after(x.region, &x.rule))));
        }
        match out.len() {
            0 => Err(Error::Msg(format!("no check {name}"))),
            1 => Ok(match out.remove(0) {
                Need::Via(_, n) => *n,
                n => n,
            }),
            _ => Ok(Need::One(out)),
        }
    }

    fn entrances(&self, name: &str) -> Res<Need> {
        let r: RegionId = self.w.region(name).ok_or_else(|| Error::Msg(format!("no region {name}")))?;
        let mut out: Vec<Need> = Vec::new();
        if r == self.w.root {
            out.push(Need::Said("where Link starts".to_string()));
        }
        for x in self.w.exits.iter().filter(|x| x.to == r) {
            out.push(Need::Via(x.name.clone(), Box::new(self.after(x.from, &x.rule))));
        }
        Ok(if out.is_empty() { Need::Said("no entrance leads here".to_string()) } else { Need::One(out) })
    }

    fn providers(&self, name: &str) -> Res<Need> {
        let i: ItemId = self.w.item(name).filter(|i| self.ev.contains(i)).ok_or_else(|| Error::Msg(format!("no event {name}")))?;
        let mut out: Vec<Need> = Vec::new();
        if self.w.start.iter().any(|(s, c)| *s == i && *c > 0) {
            out.push(Need::Said("given at the start".to_string()));
        }
        for l in self.w.locs.iter().filter(|l| l.event == Some(i)) {
            out.push(Need::Via(l.name.clone(), Box::new(self.after(l.region, &l.rule))));
        }
        Ok(if out.is_empty() { Need::Said("nothing provides this event".to_string()) } else { Need::One(out) })
    }

    fn placed(&self) -> BM<&str, ItemId> {
        let free: BS<LocId> = self.p.pk.free.iter().copied().collect();
        let mut out: BM<&str, ItemId> = BM::new();
        if self.c.seed.is_none() {
            for l in &self.w.real {
                if let Some(i) = self.p.vanilla.get(*l) {
                    out.insert(plain(&self.w.locs[*l].name), i);
                }
            }
            return out;
        }
        for l in self.w.real.iter().filter(|l| !free.contains(*l)) {
            if let Some(i) = self.p.base.get(*l) {
                out.insert(plain(&self.w.locs[*l].name), i);
            }
        }
        for (k, v) in &self.c.items {
            if let Some(i) = self.w.item(unshown(v)).or_else(|| self.w.item(v)) {
                out.insert(plain(k), i);
            }
        }
        out
    }

    fn holders(&self, i: ItemId, k: u32) -> Need {
        let mut out: Vec<Need> = Vec::new();
        if self.w.start.iter().any(|(s, c)| *s == i && *c >= k) {
            out.push(Need::Said("given at the start".to_string()));
        }
        for (n, _) in self.placed().into_iter().filter(|(_, x)| *x == i) {
            out.push(self.go("check", n, n, String::new()));
        }
        if out.is_empty() {
            return Need::Said("no check holds a copy".to_string());
        }
        if k > 1 { Need::Of(k, out) } else { Need::One(out) }
    }

    fn held(&self, name: &str) -> String {
        match self.placed().get(name) {
            Some(i) if self.c.seed.is_none() => format!("vanilla item: {}", shown(self.name(*i))),
            Some(i) => format!("holds {}", shown(self.name(*i))),
            None if self.c.seed.is_some() && self.c.items.contains_key(name) => format!("holds {}", shown(&self.c.items[name])),
            None => String::new(),
        }
    }
}

pub fn expand(p: &Prep, words: &Words, c: &Chosen, node_ref: &str) -> Res<Node> {
    if c.race {
        return Err(Error::Msg(RACE.to_string()));
    }
    let path: Vec<&str> = node_ref.split(SEP).collect();
    let last: &str = path.last().copied().unwrap_or_default();
    let (kind, name): (&str, &str) = last.split_once(':').ok_or_else(|| Error::Msg(format!("not a node: {last}")))?;
    let ev: BS<ItemId> = p.w.locs.iter().filter_map(|l| l.event).collect();
    let x: Ctx = Ctx { p, w: &p.w, words, c, ev, at: node_ref.to_string(), path };
    let base: String = if c.seed.is_none() { "vanilla, no seed is loaded".to_string() } else { "as this seed has them".to_string() };
    let (kind, label, also, note, need): (&'static str, String, String, String, Need) = match kind {
        "check" => ("check", name.to_string(), String::new(), x.held(name), x.check(name)?),
        "region" => ("region", name.to_string(), String::new(), String::new(), x.entrances(name)?),
        "event" => ("event", name.to_string(), String::new(), String::new(), x.providers(name)?),
        "item" => {
            let (n, k): (&str, u32) = name.rsplit_once('#').and_then(|(n, k)| Some((n, k.parse().ok()?))).ok_or_else(|| Error::Msg(format!("not an item node: {last}")))?;
            let i: ItemId = p.w.item(n).filter(|i| !x.ev.contains(i)).ok_or_else(|| Error::Msg(format!("no item {n}")))?;
            let label: String = if k > 1 { format!("{k} x {}", shown(n)) } else { shown(n).to_string() };
            ("item", label, x.also(i, k), base, x.holders(i, k))
        }
        _ => return Err(Error::Msg(format!("not a node kind: {kind}"))),
    };
    Ok(Node { r: node_ref.to_string(), kind, label, also, note, need })
}

fn need_json(n: &Need) -> Json {
    let list = |v: &[Need]| Json::Arr(v.iter().map(need_json).collect());
    match n {
        Need::All(v) => Json::obj().with("t", "all".into()).with("items", list(v)),
        Need::One(v) => Json::obj().with("t", "one".into()).with("items", list(v)),
        Need::Of(k, v) => Json::obj().with("t", "of".into()).with("k", Json::Int(i64::from(*k))).with("items", list(v)),
        Need::Via(l, b) => Json::obj().with("t", "via".into()).with("label", l.as_str().into()).with("need", need_json(b)),
        Need::Said(t) => Json::obj().with("t", "said".into()).with("text", t.as_str().into()),
        Need::Go(l) => Json::obj().with("t", "go".into()).with("r", l.r.as_str().into()).with("kind", l.kind.into()).with("label", l.label.as_str().into()).with("also", l.also.as_str().into()).with("above", l.above.into()),
    }
}

pub fn json(n: &Node) -> Json {
    Json::obj().with("r", n.r.as_str().into()).with("kind", n.kind.into()).with("label", n.label.as_str().into()).with("also", n.also.as_str().into()).with("note", n.note.as_str().into()).with("need", need_json(&n.need))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::slice::data::Data;
    use ootrr_core::json::Json;
    use ootrr_core::settings::{Settings, Value};
    use ootrr_core::slice::generate::prepare;

    use crate::need::{Logic, words};

    struct Rig {
        p: Prep,
        w: Words,
        c: Chosen,
    }

    fn rig(s: Settings, seed: Option<&str>, items: &[(&str, &str)]) -> Rig {
        let d: Data = Data::load().unwrap();
        let c: Chosen = Chosen { settings: s, seed: seed.map(str::to_string), items: items.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), race: false, warnings: Vec::new() };
        let p: Prep = prepare(&d, &c.settings, c.seed.as_deref().unwrap_or("map viewer"), &[]).unwrap();
        Rig { p, w: words().unwrap(), c }
    }

    fn plainly() -> Rig {
        rig(Settings::default(), None, &[])
    }

    fn at(r: &Rig, s: &str) -> Node {
        expand(&r.p, &r.w, &r.c, s).unwrap()
    }

    fn links(n: &Need, out: &mut Vec<Link>) {
        match n {
            Need::All(v) | Need::One(v) | Need::Of(_, v) => v.iter().for_each(|x| links(x, out)),
            Need::Via(_, x) => links(x, out),
            Need::Said(_) => {}
            Need::Go(l) => out.push(l.clone()),
        }
    }

    fn labels(n: &Need) -> Vec<String> {
        let mut v: Vec<Link> = Vec::new();
        links(n, &mut v);
        v.into_iter().map(|l| l.label).collect()
    }

    fn vias(n: &Need) -> Vec<(&str, &Need)> {
        match n {
            Need::One(v) | Need::All(v) => v.iter().filter_map(|x| if let Need::Via(l, i) = x { Some((l.as_str(), &**i)) } else { None }).collect(),
            _ => Vec::new(),
        }
    }

    fn required(n: &Need) -> BS<String> {
        match n {
            Need::All(v) => v.iter().flat_map(required).collect(),
            Need::One(v) => {
                let mut sets: Vec<BS<String>> = v.iter().map(required).collect();
                let mut out: BS<String> = sets.pop().unwrap_or_default();
                for s in sets {
                    out.retain(|x| s.contains(x));
                }
                out
            }
            Need::Of(..) | Need::Said(_) => BS::new(),
            Need::Via(_, x) => required(x),
            Need::Go(l) => BS::from([l.r.rsplit(SEP).next().unwrap_or_default().to_string()]),
        }
    }

    fn flat(n: &Need, out: &mut Vec<String>) {
        match n {
            Need::All(v) | Need::One(v) | Need::Of(_, v) => v.iter().for_each(|x| flat(x, out)),
            Need::Via(l, x) => {
                out.push(l.clone());
                flat(x, out);
            }
            Need::Said(s) => out.push(s.clone()),
            Need::Go(l) => out.push(l.label.clone()),
        }
    }

    #[test]
    #[ignore]
    fn prepare_is_timed() {
        let d: Data = Data::load().unwrap();
        let s: Settings = Settings::default();
        for n in 0..3 {
            let t: std::time::Instant = std::time::Instant::now();
            let p: Prep = prepare(&d, &s, "map viewer", &[]).unwrap();
            println!("PREPARE run {n}: {:?}, {} locs, {} exits", t.elapsed(), p.w.locs.len(), p.w.exits.len());
        }
    }

    #[test]
    fn the_zoras_shop_leads_to_its_region_and_the_region_to_one_entrance() {
        let r: Rig = plainly();
        let shop: Node = at(&r, "check:ZD Shop Left Side Bottom Right");
        assert_eq!(shop.need, Need::All(vec![
            Need::Go(Link { r: "check:ZD Shop Left Side Bottom Right > region:ZD Shop".to_string(), kind: "region", label: "ZD Shop".to_string(), also: String::new(), above: false }),
            Need::Go(Link { r: "check:ZD Shop Left Side Bottom Right > item:Progressive Wallet#2".to_string(), kind: "item", label: "2 x Progressive Wallet".to_string(), also: String::new(), above: false }),
        ]));
        assert_eq!(shop.note, "vanilla item: Buy Zora Tunic");
        let reg: Node = at(&r, "check:ZD Shop Left Side Bottom Right > region:ZD Shop");
        assert_eq!(reg.r, "check:ZD Shop Left Side Bottom Right > region:ZD Shop");
        let v: Vec<(&str, &Need)> = vias(&reg.need);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].0, "Zoras Domain -> ZD Shop");
        let mut l: Vec<String> = Vec::new();
        flat(v[0].1, &mut l);
        assert_eq!(l, ["Zoras Domain", "Blue Fire", "Buy Blue Fire", "as child"]);
        assert!(!l.iter().any(|x| x.contains("Water Temple")));
        let req: BS<String> = required(v[0].1);
        assert_eq!(req, BS::from(["region:Zoras Domain".to_string()]));
    }

    #[test]
    fn zoras_domain_has_a_lake_hylia_entrance_that_wants_the_water_temple_for_an_adult() {
        let r: Rig = plainly();
        let n: Node = at(&r, "region:Zoras Domain");
        let v: Vec<(&str, &Need)> = vias(&n.need);
        let names: Vec<&str> = v.iter().map(|(l, _)| *l).collect();
        assert!(names.contains(&"Lake Hylia -> Zoras Domain") && names.contains(&"ZR Behind Waterfall -> Zoras Domain"), "{names:?}");
        let lake: &Need = v.iter().find(|(l, _)| *l == "Lake Hylia -> Zoras Domain").unwrap().1;
        let mut l: Vec<String> = Vec::new();
        flat(lake, &mut l);
        assert!(l.contains(&"Water Temple Clear".to_string()) && l.contains(&"as adult".to_string()) && l.contains(&"as child".to_string()), "{l:?}");
        let mut ev: Vec<Link> = Vec::new();
        links(lake, &mut ev);
        let wt: &Link = ev.iter().find(|x| x.label == "Water Temple Clear").unwrap();
        assert_eq!((wt.kind, wt.r.as_str()), ("event", "region:Zoras Domain > event:Water Temple Clear"));
        let req: BS<String> = required(lake);
        assert!(!req.contains("event:Water Temple Clear") && !req.contains("item:Iron Boots#1"), "{req:?}");
    }

    #[test]
    fn an_event_lists_its_providers() {
        let r: Rig = plainly();
        let n: Node = at(&r, "event:Water Temple Clear");
        let v: Vec<(&str, &Need)> = vias(&n.need);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].0, "Water Temple Clear from Morpha Boss Room");
        let mut l: Vec<String> = Vec::new();
        flat(v[0].1, &mut l);
        assert_eq!(l, ["Morpha Boss Room", "Defeat Morpha"]);
        assert!(expand(&r.p, &r.w, &r.c, "event:Progressive Hookshot").is_err());
        assert!(expand(&r.p, &r.w, &r.c, "item:Water Temple Clear#1").is_err());
        let sub: Node = at(&r, "event:Water Temple Lobby Subrule 1");
        assert_eq!(vias(&sub.need).len(), 1);
    }

    #[test]
    fn the_longshot_lists_its_two_vanilla_holders_in_name_order() {
        let r: Rig = plainly();
        let n: Node = at(&r, "item:Progressive Hookshot#2");
        assert_eq!((n.label.as_str(), n.also.as_str()), ("2 x Progressive Hookshot", "Longshot"));
        assert_eq!(n.note, "vanilla, no seed is loaded");
        let Need::Of(2, v) = &n.need else {
            panic!("{:?}", n.need)
        };
        assert_eq!(labels(&Need::All(v.clone())), ["Graveyard Dampe Race Hookshot Chest", "Water Temple Longshot Chest"]);
        let one: Node = at(&r, "item:Progressive Hookshot#1");
        assert_eq!(one.also, "Hookshot");
        assert!(matches!(one.need, Need::One(_)));
    }

    #[test]
    fn a_seed_lists_where_it_put_the_copies_and_not_the_vanilla_ones() {
        let r: Rig = rig(Settings::default(), Some("s"), &[("KF Midos Top Left Chest", "Progressive Hookshot"), ("KF Midos Top Right Chest", "Progressive Hookshot")]);
        let n: Node = at(&r, "item:Progressive Hookshot#2");
        assert_eq!(n.note, "as this seed has them");
        let l: Vec<String> = labels(&n.need);
        println!("{l:?}");
        assert!(l.contains(&"KF Midos Top Left Chest".to_string()) && l.contains(&"KF Midos Top Right Chest".to_string()));
        assert!(!l.contains(&"Graveyard Dampe Race Hookshot Chest".to_string()) && !l.contains(&"Water Temple Longshot Chest".to_string()), "{l:?}");
        let chest: Node = at(&r, "check:KF Midos Top Left Chest");
        assert_eq!(chest.note, "holds Progressive Hookshot");
    }

    #[test]
    fn a_race_seed_gets_a_refusal_and_nothing_else() {
        let mut r: Rig = plainly();
        r.c.race = true;
        for s in ["check:ZD Shop Left Side Bottom Right", "item:Progressive Hookshot#2", "nonsense"] {
            assert_eq!(expand(&r.p, &r.w, &r.c, s).unwrap_err().to_string(), RACE);
        }
    }

    #[test]
    fn a_bad_reference_is_refused() {
        let r: Rig = plainly();
        for s in ["", "nonsense", "check:No Such Check", "region:No Such Region", "item:Progressive Hookshot", "item:Progressive Hookshot#x", "wall:Zoras Domain"] {
            assert!(expand(&r.p, &r.w, &r.c, s).is_err(), "{s}");
        }
    }

    #[test]
    fn a_name_in_two_regions_gives_two_branches() {
        let r: Rig = plainly();
        let mut seen: BM<&str, Vec<&str>> = BM::new();
        for l in r.p.w.locs.iter().filter(|l| l.event.is_none()) {
            seen.entry(plain(&l.name)).or_default().push(&r.p.w.regions[l.region].name);
        }
        let two: Vec<(&&str, &Vec<&str>)> = seen.iter().filter(|(_, v)| v.len() > 1).collect();
        println!("{} names stand in two or more regions, e.g. {:?}", two.len(), two.first());
        let (name, regions): (&&str, &Vec<&str>) = two.first().copied().unwrap();
        let n: Node = at(&r, &format!("check:{name}"));
        let v: Vec<&str> = match &n.need {
            Need::One(v) => v.iter().map(|x| if let Need::Via(l, _) = x { l.as_str() } else { "" }).collect(),
            o => panic!("{o:?}"),
        };
        assert_eq!(&v, regions);
    }

    #[test]
    fn the_chain_from_the_shop_down_to_the_longshot_can_be_walked() {
        let r: Rig = plainly();
        let mut at_r: String = "check:ZD Shop Left Side Bottom Right".to_string();
        for (want, label) in [("region", "ZD Shop"), ("region", "Zoras Domain"), ("event", "Water Temple Clear"), ("region", "Morpha Boss Room"), ("region", "Water Temple Before Boss"), ("item", "2 x Progressive Hookshot")] {
            let n: Node = at(&r, &at_r);
            let mut l: Vec<Link> = Vec::new();
            links(&n.need, &mut l);
            let k: &Link = l.iter().find(|x| x.kind == want && x.label == label).unwrap_or_else(|| panic!("{at_r}: {:?}", labels(&n.need)));
            assert!(!k.above);
            at_r = k.r.clone();
        }
        let r2: String = at_r;
        let n: Node = at(&r, &r2);
        assert_eq!(n.kind, "item");
        assert_eq!(n.r.matches(SEP).count(), 6);
        assert_eq!(labels(&n.need), ["Graveyard Dampe Race Hookshot Chest", "Water Temple Longshot Chest"]);
        let chest: Node = at(&r, &format!("{}{SEP}check:Water Temple Longshot Chest", n.r));
        assert_eq!(labels(&chest.need), ["Water Temple Dark Link Region"]);
    }

    #[test]
    fn a_node_already_above_is_marked_and_the_water_temple_comes_back_to_itself() {
        let r: Rig = plainly();
        let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::from(["item:Progressive Hookshot#2".to_string()]);
        let mut found: Option<Link> = None;
        let mut steps: usize = 0;
        while let Some(s) = queue.pop_front() {
            steps += 1;
            if steps > 4000 || found.is_some() {
                break;
            }
            let n: Node = at(&r, &s);
            let mut l: Vec<Link> = Vec::new();
            links(&n.need, &mut l);
            for k in l {
                if k.above {
                    if found.is_none() {
                        found = Some(k.clone());
                    }
                } else if k.r.matches(SEP).count() < 14 {
                    queue.push_back(k.r);
                }
            }
        }
        let k: Link = found.expect("no cycle found");
        println!("cycle after {steps} expansions: {}", k.r);
        let segs: Vec<&str> = k.r.split(SEP).collect();
        let last: &str = segs[segs.len() - 1];
        assert!(segs[..segs.len() - 1].contains(&last));
        let n: Node = at(&r, &k.r);
        assert!(matches!(n.kind, "item" | "region" | "event" | "check"));
    }

    #[test]
    fn a_cycle_through_the_water_temple_reaches_the_longshot_that_opens_it() {
        let r: Rig = plainly();
        let start: &str = "item:Progressive Hookshot#2 > check:Water Temple Longshot Chest";
        let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::from([start.to_string()]);
        let mut hit: Option<String> = None;
        let mut steps: usize = 0;
        while let Some(s) = queue.pop_front() {
            steps += 1;
            if steps > 6000 {
                break;
            }
            let n: Node = at(&r, &s);
            let mut l: Vec<Link> = Vec::new();
            links(&n.need, &mut l);
            for k in l {
                if k.above && k.label == "2 x Progressive Hookshot" {
                    hit = Some(k.r.clone());
                } else if !k.above && k.kind != "item" || (k.kind == "item" && !k.above && k.label.contains("Hookshot")) {
                    queue.push_back(k.r);
                }
            }
            if hit.is_some() {
                break;
            }
        }
        println!("Longshot cycle after {steps} expansions: {hit:?}");
        let h: String = hit.expect("the Water Temple never comes back to the Longshot");
        assert!(h.starts_with(start));
        assert!(h.contains("Water Temple"));
    }

    fn all_on() -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in [("shuffle_skulltulas", "all"), ("shuffle_pots", "all"), ("shuffle_crates", "all"), ("shuffle_rocks", "all"), ("shuffle_grass", "all"), ("shuffle_freestanding_items", "all")] {
            s.set(k, Value::s(v)).unwrap_or_else(|e| panic!("{k}: {e}"));
        }
        s.finish().unwrap()
    }

    fn missing(r: &Rig, lg: &Logic) -> (usize, Vec<String>) {
        let have: BS<&str> = r.p.w.locs.iter().filter(|l| l.event.is_none()).map(|l| plain(&l.name)).collect();
        let mut odd: Vec<String> = Vec::new();
        let mut all: usize = 0;
        for n in lg.names() {
            all += 1;
            if !have.contains(n.as_str()) {
                odd.push(n.clone());
            }
        }
        (all, odd)
    }

    #[test]
    fn every_check_the_card_lists_is_a_check_of_the_world() {
        let lg: Logic = Logic::load().unwrap();
        let plain_r: Rig = plainly();
        let (all, odd): (usize, Vec<String>) = missing(&plain_r, &lg);
        println!("default settings: {} of {all} names have no check in the world, e.g. {:?}", odd.len(), odd.iter().take(8).collect::<Vec<_>>());
        let world: Vec<&String> = odd.iter().filter(|n| lg.paths(n).iter().any(|p| p.get("layer").and_then(Json::as_str) == Some("world"))).collect();
        println!("of those, {} come from the world files: {world:?}", world.len());
        assert!(world.is_empty(), "{world:?}");
        let on: Rig = rig(all_on(), None, &[]);
        let (all, odd): (usize, Vec<String>) = missing(&on, &lg);
        println!("every layer on: {} of {all} names have no check in the world: {odd:?}", odd.len());
        assert_eq!(odd, ["Market Potion Shop Free Bottle", "Market Potion Shop Red Potion"]);
    }

    #[test]
    fn the_separator_is_in_no_name_of_the_world() {
        let r: Rig = rig(all_on(), None, &[]);
        let w: &World = &r.p.w;
        let bad: Vec<&String> = w.regions.iter().map(|x| &x.name).chain(w.locs.iter().map(|x| &x.name)).chain(w.items.names.iter()).filter(|n| n.contains(SEP)).collect();
        assert!(bad.is_empty(), "{bad:?}");
        let hash: Vec<&String> = w.items.names.iter().filter(|n| n.contains('#')).collect();
        assert!(hash.is_empty(), "{hash:?}");
    }
}
