use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};

use ootrr_core::byml::Node;
use ootrr_core::difficulty::ambush::fresh;
use ootrr_core::difficulty::gates::{PREFIX, SEED, all as all_gates};
use ootrr_core::json::Json;

use crate::boxes::ENEMY;
use crate::links::{self, Links};
use crate::maps::{num, vec3};
use crate::names::{Marks, Names, Scope};

pub const TAGS: [&str; 8] = ["base", "ootrr", "enemy", "vanilla", "gate", "gold", "skull", "other"];
pub const KINDS: [&str; 2] = ["Static", "Dynamic"];
const SAME_PLACE: f64 = 1e-4;
const LOOSE: usize = 32;

pub type Docs = [Option<Node>; 2];

#[derive(Clone, Copy)]
struct Act<'a> {
    hash: Option<u64>,
    kind: &'static str,
    node: &'a Node,
}

struct Change<'a> {
    was: Option<(usize, Act<'a>)>,
    now: Option<Act<'a>>,
    status: Vec<&'static str>,
    keys: Vec<String>,
}

pub fn hash_of(a: &Node) -> Option<u64> {
    match a.get("Hash") {
        Some(Node::U64(h)) => Some(*h),
        Some(Node::I64(h)) => Some(*h as u64),
        Some(Node::U32(h)) => Some(*h as u64),
        Some(Node::I32(h)) => Some(*h as u64),
        _ => None,
    }
}

fn acts<'a>(docs: [Option<&'a Node>; 2]) -> Vec<Act<'a>> {
    let mut out: Vec<Act> = Vec::new();
    for (kind, d) in KINDS.into_iter().zip(docs) {
        for node in d.and_then(|d| d.get("Actors")).and_then(Node::as_arr).unwrap_or(&[]) {
            out.push(Act { hash: hash_of(node), kind, node });
        }
    }
    out
}

fn place(a: &Node) -> [f64; 3] {
    vec3(a.get("Translate")).unwrap_or([0.0; 3])
}

fn name(a: &Node) -> &str {
    a.get("Gyaml").and_then(Node::as_str).filter(|s| !s.is_empty()).unwrap_or("(no name)")
}

fn keys_of<'a>(a: &'a Node, b: &'a Node) -> BS<&'a str> {
    let keys = |n: &'a Node| -> Vec<&'a str> {
        match n {
            Node::Map(m) => m.iter().map(|e| e.0.as_str()).collect(),
            _ => Vec::new(),
        }
    };
    keys(a).into_iter().chain(keys(b)).collect()
}

fn changed(a: &Node, b: &Node) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in keys_of(a, b) {
        match (a.get(k), b.get(k)) {
            (x, y) if x == y => {}
            (Some(x @ Node::Map(_)), Some(y @ Node::Map(_))) => out.extend(keys_of(x, y).into_iter().filter(|j| x.get(j) != y.get(j)).map(|j| format!("{k}.{j}"))),
            _ => out.push(k.to_string()),
        }
    }
    out
}

fn change<'a>(was: Option<(usize, Act<'a>)>, now: Option<Act<'a>>) -> Change<'a> {
    let (mut status, mut keys): (Vec<&'static str>, Vec<String>) = (Vec::new(), Vec::new());
    match (&was, &now) {
        (None, _) => status.push("added"),
        (_, None) => status.push("removed"),
        (Some((_, w)), Some(n)) => {
            keys = changed(w.node, n.node);
            let (p, q): ([f64; 3], [f64; 3]) = (place(w.node), place(n.node));
            if (0..3).any(|i| (p[i] - q[i]).abs() > SAME_PLACE) {
                status.push("moved");
            }
            if name(w.node) != name(n.node) {
                status.push("changed");
            }
            if w.kind != n.kind {
                keys.push(format!("file {} to {}", w.kind, n.kind));
            }
            if status.is_empty() {
                status.push("edited");
            }
        }
    }
    Change { was, now, status, keys }
}

fn compare<'a>(game: &[Act<'a>], modded: &[Act<'a>]) -> Vec<Change<'a>> {
    let mut order: Vec<Option<u64>> = Vec::new();
    let mut by: HM<Option<u64>, (Vec<(usize, Act)>, Vec<Act>)> = HM::new();
    for (i, a) in game.iter().enumerate() {
        by.entry(a.hash)
            .or_insert_with(|| {
                order.push(a.hash);
                Default::default()
            })
            .0
            .push((i, *a));
    }
    for a in modded {
        by.entry(a.hash)
            .or_insert_with(|| {
                order.push(a.hash);
                Default::default()
            })
            .1
            .push(*a);
    }
    let mut out: Vec<Change> = Vec::new();
    for h in order {
        let Some((left, mut right)) = by.remove(&h) else {
            continue;
        };
        let mut rest: Vec<(usize, Act)> = Vec::new();
        for l in left {
            match right.iter().position(|r| r.kind == l.1.kind && r.node == l.1.node) {
                Some(i) => {
                    right.remove(i);
                }
                None => rest.push(l),
            }
        }
        for i in 0..rest.len().max(right.len()) {
            out.push(change(rest.get(i).copied(), right.get(i).copied()));
        }
    }
    out
}

fn gate_of(logic: &str) -> Option<u32> {
    let t: &str = logic.strip_prefix("Logic/Module/")?.strip_prefix(PREFIX)?;
    let n: usize = t.bytes().take_while(u8::is_ascii_digit).count();
    t[..n].parse().ok()
}

fn gates(docs: &[&Node]) -> BM<u64, u32> {
    let mut out: BM<u64, u32> = BM::new();
    let mut ids: BS<u32> = BS::new();
    for g in docs.iter().flat_map(|d| d.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[])) {
        let Some(id) = g.get("Logic").and_then(Node::as_str).and_then(gate_of) else {
            continue;
        };
        ids.insert(id);
        for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
            if let Some(Node::U64(h)) = r.get("Reference") {
                out.insert(*h, id);
            }
        }
    }
    for id in ids {
        for j in 0..LOOSE {
            out.entry(fresh(&[], &format!("{SEED} gate {id} guard loose {j}"))).or_insert(id);
        }
    }
    out
}

fn gate_name(id: u32) -> String {
    match all_gates().iter().find(|g| g.id as u32 == id) {
        Some(g) => format!("gate {id}: {}", g.name),
        None => format!("gate {id}"),
    }
}

fn skull(n: &str, gold: bool) -> Option<&'static str> {
    if gold || n.starts_with("Enemy_Skulltula_Gold") {
        Some("gold")
    } else if n.starts_with("Enemy_Skulltula") || n.starts_with("Enemy_Skullwalltula") {
        Some("skull")
    } else {
        None
    }
}

fn tags(n: &str, gold: bool, gate: bool, status: &[&str]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = vec![if status.is_empty() { "base" } else { "ootrr" }];
    let k: Option<&'static str> = skull(n, gold);
    if n.starts_with(ENEMY) && k != Some("gold") {
        if status.is_empty() {
            out.push("vanilla");
        } else if status.iter().any(|s| ["added", "moved", "changed"].contains(s)) {
            out.push("enemy");
        }
    }
    if gate && status != ["removed"] {
        out.push("gate");
    }
    out.extend(k);
    if out == ["ootrr"] {
        out.push("other");
    }
    out
}

fn round(v: f64, n: i32) -> f64 {
    let k: f64 = 10f64.powi(n);
    (v * k).round_ties_even() / k
}

fn nums(v: &[f64], n: i32) -> Json {
    Json::Arr(v.iter().map(|x| Json::Num(round(*x, n))).collect())
}

fn ints(v: &[usize]) -> Json {
    Json::Arr(v.iter().map(|i| Json::Int(*i as i64)).collect())
}

fn text(h: Option<u64>) -> String {
    h.map(|h| h.to_string()).unwrap_or_default()
}

fn row(a: &Act) -> Json {
    let mut j: Json = Json::obj().with("h", text(a.hash).into()).with("n", name(a.node).into()).with("p", nums(&place(a.node), 4)).with("f", a.kind.into());
    if a.node.get("Translate").is_none() {
        j.put("nopos", Json::Int(1));
    }
    if let Some(r) = a.node.get("Rotate").and_then(Node::as_arr) {
        let r: Vec<f64> = r.iter().filter_map(num).collect();
        j.put("r", nums(&r, 3));
    }
    if let Some(sc) = a.node.get("Scale").and_then(Node::as_arr) {
        let sc: Vec<f64> = sc.iter().filter_map(num).collect();
        if sc.len() == 3 {
            j.put("sc", nums(&sc, 3));
        }
    }
    if let Some(dynm) = a.node.get("Dynamic") {
        for (k, out_k) in [
            ("Drop__DropActor", "drop"),
            ("Drop__DropTable", "dtab"),
            ("Drop__DropActor_Substitute", "dsub"),
            ("Drop__CheckActor", "dchk"),
        ] {
            if let Some(s) = dynm.get(k).and_then(Node::as_str).filter(|s| !s.is_empty()) {
                j.put(out_k, s.into());
            }
        }
    }
    j
}

struct Index<'a> {
    names: &'a Names,
    here: Vec<usize>,
    at: HM<usize, usize>,
    src: Vec<usize>,
}

impl Index<'_> {
    fn pick(&mut self, k: usize) -> usize {
        if let Some(i) = self.at.get(&k) {
            return *i;
        }
        self.at.insert(k, self.src.len());
        self.src.push(k);
        self.src.len() - 1
    }

    fn mark(&mut self, j: &mut Json, a: &Act) {
        let m: Marks = self.names.marks(&text(a.hash), name(a.node), &self.here);
        if !m.filters.is_empty() {
            j.put("nf", Json::strs(m.filters.iter().copied()));
        }
        if !m.rows.is_empty() {
            let d: Vec<usize> = m.rows.iter().map(|k| self.pick(*k)).collect();
            j.put("dn", ints(&d));
        }
        if let Some(g) = self.names.golds.get(&text(a.hash)) {
            j.put("check", g.as_str().into());
        }
    }

    fn done(mut self) -> Json {
        let seen: BS<usize> = self.src.iter().copied().collect();
        let lost: Vec<usize> = self.here.iter().copied().filter(|k| !seen.contains(k)).collect();
        let absent: Vec<Json> = lost
            .into_iter()
            .map(|k| Json::obj().with("d", Json::Int(self.pick(k) as i64)).with("f", Json::strs(self.names.entries[k].filters.iter().copied())))
            .collect();
        let n: &Names = self.names;
        let with: usize = self.src.iter().filter(|k| n.entries[**k].known(&n.logic).is_some()).count();
        let logic: Json = Json::obj().with("with", Json::Int(with as i64)).with("without", Json::Int((self.src.len() - with) as i64)).with("known", true.into());
        let src: Vec<Json> = self.src.iter().map(|k| n.entries[*k].json(*k, &n.logic)).collect();
        Json::obj().with("src", Json::Arr(src)).with("absent", Json::Arr(absent)).with("logic", logic)
    }
}

pub fn actors(game: &Docs, mods: &[(String, Docs)], map: &str, names: &Names, scope: &Scope) -> Json {
    let own: Vec<Act> = acts([game[0].as_ref(), game[1].as_ref()]);
    let mut ix: Index = Index { names, here: names.here(scope), at: HM::new(), src: Vec::new() };
    let mut notes: Vec<String> = Vec::new();
    let mut alters: HM<usize, Vec<usize>> = HM::new();
    let mut gated: BM<u64, BM<usize, u32>> = BM::new();
    let mut diffs: Vec<(Vec<Change>, BM<u64, u32>)> = Vec::new();
    for (i, (who, docs)) in mods.iter().enumerate() {
        let whole: [Option<&Node>; 2] = [0, 1].map(|k| docs[k].as_ref().or(game[k].as_ref()));
        let list: Vec<&Node> = whole.iter().copied().flatten().collect();
        let g: BM<u64, u32> = gates(&list);
        let d: Vec<Change> = compare(&own, &acts(whole));
        for (k, _) in d.iter().filter_map(|x| x.was) {
            alters.entry(k).or_default().push(i);
        }
        for (h, id) in &g {
            gated.entry(*h).or_default().insert(i, *id);
        }
        let have: BS<u32> = g.values().copied().collect();
        let missing: Vec<String> = all_gates().iter().filter(|x| x.map == map && !have.contains(&(x.id as u32))).map(|x| format!("gate {} ({})", x.id, x.name)).collect();
        if !missing.is_empty() {
            notes.push(format!("{who} has no {}: the mod source lists it for this map", missing.join(", ")));
        }
        if docs.iter().all(Option::is_none) {
            notes.push(format!("{who} has no placement file of this map: it changes no placed actor here"));
        }
        diffs.push((d, g));
    }
    let gold = |h: Option<u64>| names.golds.contains_key(&text(h));
    let mut tie_docs: Vec<&Node> = [game[0].as_ref(), game[1].as_ref()].into_iter().flatten().collect();
    for (_, mdocs) in mods {
        for md in mdocs.iter().flatten() {
            tie_docs.push(md);
        }
    }
    let ties: Links = links::read_slice(&tie_docs);
    let mut rows: Vec<Json> = Vec::new();
    for (k, a) in own.iter().enumerate() {
        let mut j: Json = row(a);
        j.put("tags", Json::strs(tags(name(a.node), gold(a.hash), false, &[])));
        j.put("by", ints(alters.get(&k).map(Vec::as_slice).unwrap_or(&[])));
        let g: Option<&BM<usize, u32>> = a.hash.and_then(|h| gated.get(&h));
        let mut o: Json = Json::obj();
        for (i, id) in g.into_iter().flatten() {
            o.put(&i.to_string(), Json::Int(*id as i64));
        }
        if let Some(id) = g.and_then(|g| g.values().next()) {
            j.put("gatename", gate_name(*id).into());
        }
        j.put("gate", o);
        ix.mark(&mut j, a);
        if let Some(h) = a.hash {
            ties.put(h, &mut j);
        }
        rows.push(j);
    }
    let mut totals: Vec<Json> = Vec::new();
    for (i, (d, g)) in diffs.iter().enumerate() {
        let mut count: BM<&str, i64> = BM::new();
        for x in d {
            let Some(a) = x.now.or(x.was.map(|w| w.1)) else {
                continue;
            };
            let id: Option<u32> = a.hash.and_then(|h| g.get(&h)).copied();
            let mut t: Vec<&'static str> = tags(name(a.node), gold(a.hash), id.is_some(), &x.status);
            let mut j: Json = row(&a);
            j.put("m", Json::Int(i as i64));
            j.put("s", Json::strs(x.status.iter().copied()));
            j.put("keys", Json::strs(x.keys.iter().map(String::as_str)));
            if let Some(id) = id.filter(|_| x.now.is_some()) {
                j.put("gatename", gate_name(id).into());
            }
            if let Some((_, w)) = x.was {
                j.put("was", Json::obj().with("n", name(w.node).into()).with("p", nums(&place(w.node), 4)));
                if let Some(s) = skull(name(w.node), gold(a.hash)).filter(|s| !t.contains(s)) {
                    t.retain(|q| *q != "other");
                    t.push(s);
                }
            }
            j.put("tags", Json::strs(t));
            ix.mark(&mut j, &a);
            if let Some(h) = a.hash {
                ties.put(h, &mut j);
            }
            for s in &x.status {
                *count.entry(s).or_default() += 1;
            }
            rows.push(j);
        }
        let mut t: Json = Json::obj().with("mod", mods[i].0.as_str().into());
        for k in ["added", "moved", "changed", "edited", "removed"] {
            t.put(k, Json::Int(count.get(k).copied().unwrap_or(0)));
        }
        totals.push(t.with("rows", Json::Int(d.len() as i64)));
    }
    let nopos: usize = rows.iter().filter(|r| r.get("nopos").is_some()).count();
    if nopos > 0 {
        notes.push(format!("{nopos} actors have no position in their file and are drawn at 0, 0, 0"));
    }
    Json::obj()
        .with("rows", Json::Arr(rows))
        .with("notes", Json::strs(notes.iter().map(String::as_str)))
        .with("totals", Json::Arr(totals))
        .with("game", Json::Int(own.len() as i64))
        .with("groups", ties.groups_json())
        .with("named", ix.done())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(h: u64, n: &str, x: f32) -> Node {
        let t: Node = Node::Arr(vec![Node::F32(x), Node::F32(0.0), Node::F32(0.0)]);
        Node::Map(vec![("Gyaml".into(), Node::Str(n.into())), ("Hash".into(), Node::U64(h)), ("Translate".into(), t)])
    }

    fn doc(v: Vec<Node>) -> Node {
        Node::Map(vec![("Actors".into(), Node::Arr(v))])
    }

    fn run(game: Vec<Node>, modded: Vec<Node>) -> Vec<(Vec<&'static str>, Vec<String>)> {
        let (g, m): (Node, Node) = (doc(game), doc(modded));
        compare(&acts([Some(&g), None]), &acts([Some(&m), None])).into_iter().map(|c| (c.status, c.keys)).collect()
    }

    #[test]
    fn a_mod_s_changes_are_found_by_hash() {
        let got: Vec<(Vec<&'static str>, Vec<String>)> = run(vec![act(1, "A", 0.0), act(2, "B", 0.0), act(3, "C", 0.0), act(4, "D", 0.0)], vec![act(1, "A", 0.0), act(2, "B", 5.0), act(3, "X", 0.0), act(9, "N", 0.0)]);
        let want: [(&[&str], &[&str]); 4] = [(&["moved"], &["Translate"]), (&["changed"], &["Gyaml"]), (&["removed"], &[]), (&["added"], &[])];
        assert_eq!(got.len(), 4);
        for ((s, k), (ws, wk)) in got.iter().zip(want) {
            assert_eq!(s[..], *ws);
            assert_eq!(k[..], *wk);
        }
    }

    #[test]
    fn of_two_with_one_hash_the_changed_one_is_reported() {
        let got: Vec<(Vec<&'static str>, Vec<String>)> = run(vec![act(1, "A", 0.0), act(1, "B", 0.0)], vec![act(1, "B", 0.0), act(1, "A", 9.0)]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, ["moved"]);
    }

    #[test]
    fn an_actor_that_goes_to_the_other_file_is_the_same_one() {
        let (a, none): (Node, Node) = (doc(vec![act(1, "A", 0.0)]), doc(Vec::new()));
        let c: Vec<Change> = compare(&acts([Some(&a), Some(&none)]), &acts([Some(&none), Some(&a)]));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].status, ["edited"]);
        assert_eq!(c[0].keys, ["file Static to Dynamic"]);
    }

    #[test]
    fn a_gate_s_members_are_told_by_its_group() {
        let r: Node = Node::Map(vec![("Reference".into(), Node::U64(77))]);
        let g: Node = Node::Map(vec![("Logic".into(), Node::Str(format!("Logic/Module/{PREFIX}12.x"))), ("References".into(), Node::Arr(vec![r]))]);
        let d: Node = Node::Map(vec![("AiGroups".into(), Node::Arr(vec![g]))]);
        let m: BM<u64, u32> = gates(&[&d]);
        assert_eq!(m.get(&77), Some(&12));
        assert_eq!(m.len(), LOOSE + 1);
        assert_eq!(gate_of("Logic/Module/Other_1"), None);
    }

    #[test]
    fn tags_follow_the_name_the_hash_and_what_the_mod_did() {
        assert_eq!(tags("Enemy_Keese", false, false, &["added"]), ["ootrr", "enemy"]);
        assert_eq!(tags("Enemy_Keese", false, true, &["edited"]), ["ootrr", "gate"]);
        assert_eq!(tags("Enemy_Keese", false, false, &[]), ["base", "vanilla"]);
        assert_eq!(tags("Enemy_Skulltula", false, false, &[]), ["base", "vanilla", "skull"]);
        assert_eq!(tags("Enemy_Skulltula_Gold", false, false, &[]), ["base", "gold"]);
        assert_eq!(tags("Obj_A", false, false, &[]), ["base"]);
        assert_eq!(tags("Enemy_Keese", false, false, &["removed"]), ["ootrr", "other"]);
        assert_eq!(tags("Enemy_Skulltula_Gold", false, false, &["moved"]), ["ootrr", "gold"]);
        assert_eq!(tags("Obj_A", true, false, &[]), ["base", "gold"]);
        assert_eq!(tags("Obj_A", false, true, &["removed"]), ["ootrr", "other"]);
    }
}
