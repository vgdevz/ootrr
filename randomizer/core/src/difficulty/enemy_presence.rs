use std::collections::{BTreeMap as Tree, BTreeSet as BS, HashMap as Map};

use crate::bool_exp::{self as bx, row_hash, tok, OP_AND, OP_BOOL, OP_NOT};
use crate::byml::{Byml as By, Node as Nd};
use crate::chest_slot::LIST;
use crate::difficulty::enemy_bound::{full, Counts as Ct, Row, Verdict as Vd};
use crate::enemy_rando::data::{Data, Source as Src};
use crate::enemy_rando::write::{Put, BANC};
use crate::difficulty::extras::{files, raw, EXT};
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::error::{Error as E, Res};
use crate::flags::hash_name as hn;
use crate::placement::hash_of as hof;
use crate::qol::{edit_zs, Have as Hv};
use crate::romfs::Romfs as Rf;
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const KEY: &str = "Presence";
pub const KEYS: [&str; 3] = ["FlagName", "IsCheckLazy", "IsNegation"];
pub const JOIN: &str = "_And_";
pub const NOT: &str = "_Not";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub plain: usize,
    pub exp: usize,
    pub formulas: usize,
    pub maps: usize,
    pub files: usize,
    pub unwritten: usize,
}

type Want = Tree<String, Map<u64, (String, String)>>;

pub fn flag(soul: &str) -> String {
    format!("{FP}{soul}")
}

pub fn presence(name: &str) -> Nd {
    Nd::Map(vec![(KEYS[0].to_string(), Nd::Str(name.to_string())), (KEYS[1].to_string(), Nd::Bool(true)), (KEYS[2].to_string(), Nd::Bool(false))])
}

fn table<'a>(y: &'a By, name: &str) -> Res<&'a [Nd]> {
    y.root.get("Data").and_then(|d| d.get(name)).and_then(Nd::as_arr).ok_or_else(|| E::Msg(format!("enemy souls: the game data list has no {name} table")))
}

fn has(rows: &[Nd], name: &str) -> bool {
    let k: u64 = u64::from(hn(name));
    rows.iter().any(|r| row_hash(r) == Some(k))
}

pub fn old_terms(list: &By, p: &Nd) -> Res<(String, Vec<Nd>)> {
    let Nd::Map(m) = p else {
        return Err(E::Format("enemy souls: a presence is not a map"));
    };
    if let Some(k) = m.iter().find(|e| !KEYS.contains(&e.0.as_str())) {
        return Err(E::Msg(format!("enemy souls: a presence has the key {}, which the soul formula cannot keep", k.0)));
    }
    let name: &str = p.get(KEYS[0]).and_then(Nd::as_str).filter(|s| !s.is_empty()).ok_or(E::Format("enemy souls: a presence names no flag"))?;
    if name.starts_with(FP) {
        return Err(E::Msg(format!("enemy souls: the presence {name} already asks for a soul (a second patch)")));
    }
    let k: u64 = u64::from(hn(name));
    let mut out: Vec<Nd> = if has(table(list, "Bool")?, name) {
        vec![tok(OP_BOOL, Some(k))]
    } else {
        let r: &Nd = table(list, "BoolExp")?.iter().find(|r| row_hash(r) == Some(k)).ok_or_else(|| E::Msg(format!("enemy souls: the presence flag {name} is no Bool and no BoolExp")))?;
        r.get("Values").and_then(Nd::as_arr).map(|v| v.to_vec()).ok_or_else(|| E::Msg(format!("enemy souls: {name} has no formula")))?
    };
    let neg: bool = p.get(KEYS[2]) == Some(&Nd::Bool(true));
    if neg {
        out.push(tok(OP_NOT, None));
    }
    Ok((format!("{name}{}", if neg { NOT } else { "" }), out))
}

pub fn exp_name(soul: &str, old: &str) -> String {
    format!("{soul}{JOIN}{old}")
}

pub fn formula(soul: &str, old: Vec<Nd>) -> Vec<Nd> {
    let mut v: Vec<Nd> = vec![tok(OP_BOOL, Some(u64::from(hn(soul))))];
    v.extend(old);
    v.push(tok(OP_AND, None));
    v
}

pub fn apply(a: &mut Nd, soul: &str, list: &By, exps: &mut Tree<String, Vec<Nd>>) -> Res<bool> {
    let Some(p) = a.get(KEY) else {
        a.set(KEY, presence(soul));
        return Ok(false);
    };
    let (old, terms): (String, Vec<Nd>) = old_terms(list, p)?;
    let name: String = exp_name(soul, &old);
    let f: Vec<Nd> = formula(soul, terms);
    match exps.get(&name) {
        Some(g) if *g != f => return Err(E::Msg(format!("enemy souls: two formulas named {name}"))),
        Some(_) => {}
        None => {
            exps.insert(name.clone(), f);
        }
    }
    a.set(KEY, presence(&name));
    Ok(true)
}

fn put(w: &mut Want, file: &str, h: u64, id: &str, f: &str) -> Res<()> {
    let m: &mut Map<u64, (String, String)> = w.entry(file.to_string()).or_default();
    match m.get(&h) {
        Some(x) if x.0 != id || x.1 != f => Err(E::Msg(format!("enemy souls: {file} {h:016x} is both {} and {id}", x.0))),
        Some(_) => Ok(()),
        None => {
            m.insert(h, (id.to_string(), f.to_string()));
            Ok(())
        }
    }
}

fn dir_of(file: &str) -> &str {
    file.rsplit_once('/').map_or(file, |x| x.0)
}

pub fn stage(rf: &mut Rf, have: Hv, d: &Data, rows: &[Row], puts: &[Put]) -> Res<(Vec<Ot>, Tally)> {
    stage_mode(rf, have, d, rows, puts, crate::enemy_souls::Mode::Enemies)
}

pub fn stage_mode(rf: &mut Rf, have: Hv, d: &Data, rows: &[Row], puts: &[Put], mode: crate::enemy_souls::Mode) -> Res<(Vec<Ot>, Tally)> {
    let mut t: Tally = Tally::default();
    let bound: Vec<(&Row, &str)> = rows
        .iter()
        .filter_map(|r| match &r.verdict {
            Vd::Bound(s) => Some((r, s.as_str())),
            Vd::Unbound(_) => None,
        })
        .collect();
    if bound.is_empty() {
        return Ok((Vec::new(), t));
    }
    let all: Vec<String> = files(rf)?;
    let mut want: Want = Tree::new();
    let mut need: Map<String, Option<usize>> = Map::new();
    for (r, soul) in bound {
        let f: String = flag(soul);
        match d.placement(&r.id).filter(|p| p.source == Src::Vanilla) {
            Some(p) => {
                let h: u64 = p.hash.ok_or_else(|| E::Msg(format!("enemy souls: {}: the placement has no hash", r.id)))?;
                let dir: String = format!("{BANC}{}/", p.map);
                for file in all.iter().filter(|x| x.starts_with(&dir) && x.ends_with(EXT)) {
                    put(&mut want, file, h, &r.id, &f)?;
                }
                need.insert(r.id.clone(), None);
            }
            None => {
                let ps: Vec<&Put> = puts.iter().filter(|x| x.id == r.id).collect();
                if ps.is_empty() {
                    t.unwritten += 1;
                    continue;
                }
                for x in &ps {
                    for h in &x.hashes {
                        put(&mut want, &x.file, *h, &r.id, &f)?;
                    }
                }
                need.insert(r.id.clone(), Some(ps.iter().map(|x| x.hashes.len()).sum()));
            }
        }
    }
    if let Some(soul) = d.kind("Enemy_Skulltula_Gold").filter(|k| !k.soul_exempt).and_then(|k| k.soul.as_deref()) {
        let active: bool = mode.regional() || rows.iter().any(|r| matches!(&r.verdict, Vd::Bound(s) if s == soul));
        if active {
            let f_default: String = flag(soul);
            let cd: crate::slice::data::Data = crate::slice::data::Data::load()?;
            for loc in cd.cat.locs.iter().filter(|l| l.kind == crate::slice::skulls::KIND) {
                let f: String = if mode.regional() {
                    let Some(rf_b) = crate::hints::area::area_of(&cd, &loc.name).as_deref().and_then(crate::enemy_souls::souls::region_for_area) else {
                        continue;
                    };
                    rf_b.flag.to_string()
                } else {
                    f_default.clone()
                };
                let pid: String = format!("gs/{}", loc.name);
                let mut n: usize = 0;
                for r in &loc.refs {
                    for file in &r.files {
                        put(&mut want, file, r.hash, &pid, &f)?;
                        n += 1;
                    }
                }
                if n > 0 {
                    need.insert(pid, Some(n));
                }
            }
        }
    }
    let list: By = By::parse(&raw(rf, have, LIST)?.0)?;
    let mut exps: Tree<String, Vec<Nd>> = Tree::new();
    let mut hits: Map<String, usize> = Map::new();
    let mut outs: Vec<Ot> = Vec::new();
    let mut maps: BS<String> = BS::new();
    for (file, hs) in &want {
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, file)?;
        let mut y: By = By::parse(&b)?;
        let Some(acts) = y.root.get_mut("Actors").and_then(Nd::as_arr_mut) else {
            continue;
        };
        let mut n: usize = 0;
        for a in acts.iter_mut() {
            let Some((pid, f)) = hof(a).and_then(|h| hs.get(&h)) else {
                continue;
            };
            if apply(a, f, &list, &mut exps)? {
                t.exp += 1;
            } else {
                t.plain += 1;
            }
            *hits.entry(pid.clone()).or_insert(0) += 1;
            n += 1;
        }
        if n == 0 {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        outs.push(Ot { path: file.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? });
        maps.insert(dir_of(file).to_string());
    }
    for (id, n) in &need {
        let got: usize = hits.get(id).copied().unwrap_or(0);
        if got == 0 || n.is_some_and(|n| n != got) {
            return Err(E::Msg(format!("enemy souls: {id}: its actor was found {got} times in the staged map files")));
        }
    }
    t.formulas = exps.len();
    t.maps = maps.len();
    t.files = outs.len();
    if !exps.is_empty() {
        let rows: Vec<(String, Vec<Nd>)> = exps.into_iter().collect();
        outs.push(edit_zs(rf, have, LIST, |r: &[u8]| {
            let mut y: By = By::parse(r)?;
            bx::add(&mut y, &rows, "enemy souls")?;
            y.write()
        })?);
    }
    Ok((outs, t))
}

pub fn note(c: &Ct, t: &Tally) -> String {
    format!(
        "Enemy souls: {} enemies wait for their soul in {} maps ({} as their own presence, {} under {} formulas that keep their old condition, {} extra placements not written); {}.",
        t.plain + t.exp,
        t.maps,
        t.plain,
        t.exp,
        t.formulas,
        t.unwritten,
        full(c)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_bound::{bound, counts, Why};
    use crate::enemy_rando::data::{data, Placement};
    use crate::enemy_rando::plan::{self as plan, Add, Pick};
    use crate::difficulty::{self as dm, encounters as enc, swap_mix::Mix, Opts};
    use crate::flow_sim::db::Db;
    use crate::flow_sim::expr::truth;
    use crate::flow_sim::state::{State, V};

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn row(name: &str, extra: Vec<(String, Nd)>) -> Nd {
        let mut m: Vec<(String, Nd)> = vec![("Hash".to_string(), Nd::U32(hn(name)))];
        m.extend(extra);
        Nd::Map(m)
    }

    fn planted_list() -> By {
        let bools: Vec<Nd> = ["Old_Flag", "Ootrr_EnemySoul_A"].iter().map(|n| row(n, vec![("DefaultValue".to_string(), Nd::Bool(false))])).collect();
        let exp = |n: &str, v: Vec<Nd>| row(n, vec![("ResetTypeValue".to_string(), Nd::I32(1)), ("SaveFileIndex".to_string(), Nd::I32(-1)), ("Values".to_string(), Nd::Arr(v))]);
        let exps: Vec<Nd> = vec![exp(bx::TEMPLATE, vec![tok(OP_BOOL, Some(u64::from(hn("Old_Flag"))))]), exp("Old_Exp", vec![tok(OP_BOOL, Some(u64::from(hn("Old_Flag")))), tok(OP_NOT, None)])];
        By { root: Nd::Map(vec![("Data".to_string(), Nd::Map(vec![("Bool".to_string(), Nd::Arr(bools)), ("BoolExp".to_string(), Nd::Arr(exps))]))]), version: 7, big: false }
    }

    fn old(name: &str, neg: bool, lazy: bool) -> Nd {
        Nd::Map(vec![(KEYS[0].to_string(), Nd::Str(name.to_string())), (KEYS[1].to_string(), Nd::Bool(lazy)), (KEYS[2].to_string(), Nd::Bool(neg))])
    }

    fn actor(p: Option<Nd>) -> Nd {
        let mut a: Nd = Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_X".to_string())), ("Hash".to_string(), Nd::U64(7))]);
        if let Some(p) = p {
            a.set(KEY, p);
        }
        a
    }

    fn st(soul: bool, raw: bool) -> State {
        let mut s: State = State::new();
        s.v.insert(hn("Ootrr_EnemySoul_A"), V::B(soul));
        s.v.insert(hn("Old_Flag"), V::B(raw));
        s
    }

    #[test]
    fn a_soul_presence_is_plain_without_an_old_one_and_a_formula_soul_and_old_with_one_on_planted_data() {
        let l: By = planted_list();
        let s: &str = "Ootrr_EnemySoul_A";
        let mut exps: Tree<String, Vec<Nd>> = Tree::new();
        let mut a: Nd = actor(None);
        assert!(!apply(&mut a, s, &l, &mut exps).unwrap());
        assert_eq!(a.get(KEY), Some(&presence(s)));
        assert!(exps.is_empty());
        let cases: [(&str, bool, bool); 4] = [("Old_Flag", false, false), ("Old_Flag", true, true), ("Old_Exp", false, true), ("Old_Exp", true, false)];
        for (n, neg, lazy) in cases {
            let mut a: Nd = actor(Some(old(n, neg, lazy)));
            assert!(apply(&mut a, s, &l, &mut exps).unwrap());
            let name: String = exp_name(s, &format!("{n}{}", if neg { NOT } else { "" }));
            assert_eq!(a.get(KEY), Some(&presence(&name)));
            let mut b: Nd = a.clone();
            b.set(KEY, actor(Some(old(n, neg, lazy))).get(KEY).unwrap().clone());
            assert_eq!(b, actor(Some(old(n, neg, lazy))), "only the presence changes");
        }
        assert_eq!(exps.len(), 4);
        let mut y: By = l.clone();
        bx::add(&mut y, &exps.clone().into_iter().collect::<Vec<(String, Vec<Nd>)>>(), "t").unwrap();
        let db: Db = Db::from_list(&y).unwrap();
        for (n, neg, _) in cases {
            let name: String = exp_name(s, &format!("{n}{}", if neg { NOT } else { "" }));
            let v: &[Nd] = exps.get(&name).unwrap();
            assert_eq!(v[0], tok(OP_BOOL, Some(u64::from(hn(s)))));
            assert_eq!(v.last(), Some(&tok(OP_AND, None)));
            for soul in [false, true] {
                for raw in [false, true] {
                    let base: bool = if n == "Old_Flag" { raw } else { !raw };
                    let want: bool = soul && (base != neg);
                    assert_eq!(truth(&db, &st(soul, raw), hn(&name), 0), Some(want), "{name} soul {soul} raw {raw}");
                }
            }
        }
        let mut twice: Nd = a.clone();
        assert!(apply(&mut twice, s, &l, &mut exps).is_err(), "a second patch is refused");
        let mut plain: Nd = actor(None);
        apply(&mut plain, s, &l, &mut exps).unwrap();
        assert!(apply(&mut plain, s, &l, &mut exps).is_err(), "a second patch is refused");
        assert!(apply(&mut actor(Some(old("Nope", false, true))), s, &l, &mut exps).is_err());
        let mut odd: Nd = old("Old_Flag", false, true);
        odd.set("Other", Nd::Bool(true));
        assert!(apply(&mut actor(Some(odd)), s, &l, &mut exps).is_err());
    }

    fn actors(y: &By) -> Vec<Nd> {
        y.root.get("Actors").and_then(Nd::as_arr).unwrap_or(&[]).to_vec()
    }

    fn rest(y: &By) -> Nd {
        let mut r: Nd = y.root.clone();
        r.remove("Actors");
        r
    }

    struct Seen {
        plain: usize,
        exp: usize,
        files: usize,
        maps: BS<String>,
        kept: usize,
        eager: Vec<String>,
    }

    fn strip_seals(was: &By, now: &By) -> By {
        let mut r: Nd = now.root.clone();
        let mut hashes: BS<u64> = BS::new();
        if let Some(aigs) = r.get_mut("AiGroups").and_then(Nd::as_arr_mut) {
            let mut keep: Vec<Nd> = Vec::with_capacity(aigs.len());
            for g in aigs.drain(..) {
                let is_seal: bool = g.get("Logic").and_then(Nd::as_str) == Some(crate::difficulty::enemy_seals::SEAL_MODULE);
                if is_seal {
                    if let Some(refs) = g.get("References").and_then(Nd::as_arr) {
                        for rf in refs {
                            if let Some(Nd::U64(h)) = rf.get("Reference") {
                                hashes.insert(*h);
                            }
                        }
                    }
                } else {
                    keep.push(g);
                }
            }
            *aigs = keep;
        }
        if let Some(acts) = r.get_mut("Actors").and_then(Nd::as_arr_mut) {
            if !hashes.is_empty() {
                acts.retain(|a| hof(a).is_none_or(|h| !hashes.contains(&h)));
            }
            if let Some(was_acts) = was.root.get("Actors").and_then(Nd::as_arr) {
                for a in acts.iter_mut() {
                    let (Some(h), Some(cur)) = (hof(a), a.get("Gyaml").and_then(Nd::as_str)) else {
                        continue;
                    };
                    let Some(sb) = crate::difficulty::gates::SOUL_BARRIERS.iter().find(|b| b.name == cur) else {
                        continue;
                    };
                    if was_acts.iter().any(|w| hof(w) == Some(h) && w.get("Gyaml").and_then(Nd::as_str) == Some(sb.base)) {
                        a.set("Gyaml", Nd::Str(sb.base.to_string()));
                    }
                }
            }
        }
        if hashes.is_empty() {
            return By { root: r, version: now.version, big: now.big };
        }
        for key in ["SimultaneousGroups", "FarDeleteGroups"] {
            if let Some(arr) = r.get_mut(key).and_then(Nd::as_arr_mut) {
                arr.retain(|g| {
                    let Some(acts) = g.as_arr().or_else(|| g.get("Actors").and_then(Nd::as_arr)) else {
                        return true;
                    };
                    !acts.iter().any(|x| matches!(x, Nd::U64(h) if hashes.contains(h)))
                });
                if arr.is_empty() && was.root.get(key).is_none() {
                    r.remove(key);
                }
            }
        }
        if r.get("AiGroups").and_then(Nd::as_arr).is_some_and(|a| a.is_empty()) && was.root.get("AiGroups").is_none() {
            r.remove("AiGroups");
        }
        By { root: r, version: now.version, big: now.big }
    }

    fn compare(rf: &mut Rf, outs: &[Ot], base: &dyn Fn(&mut Rf, &str) -> Vec<u8>, souls: &Map<String, Map<u64, String>>, list: &By, built: &By) -> Seen {
        let db: Db = Db::from_list(built).unwrap();
        let exps: &[Nd] = table(built, "BoolExp").unwrap();
        let mut s: Seen = Seen { plain: 0, exp: 0, files: 0, maps: BS::new(), kept: 0, eager: Vec::new() };
        let mut bad: Vec<String> = Vec::new();
        for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let was: By = By::parse(&base(rf, &o.path)).unwrap();
            let raw_now: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let now: By = strip_seals(&was, &raw_now);
            assert_eq!(rest(&was), rest(&now), "{}: something besides the actors changed", o.path);
            let (va, na): (Vec<Nd>, Vec<Nd>) = (actors(&was), actors(&now));
            assert_eq!(va.len(), na.len(), "{}", o.path);
            let want: Option<&Map<u64, String>> = souls.get(&o.path);
            let mut n: usize = 0;
            for (a, b) in va.iter().zip(&na) {
                let f: Option<&String> = hof(a).and_then(|h| want.and_then(|w| w.get(&h)));
                let Some(f) = f else {
                    if a != b {
                        bad.push(format!("{} {:?}: an unbound actor changed", o.path, hof(a)));
                    }
                    s.kept += 1;
                    continue;
                };
                n += 1;
                let mut back: Nd = b.clone();
                match a.get(KEY) {
                    Some(p) => back.set(KEY, p.clone()),
                    None => back.remove(KEY),
                };
                if &back != a {
                    bad.push(format!("{} {:?}: more than the presence changed", o.path, hof(a)));
                }
                match a.get(KEY) {
                    None => {
                        s.plain += 1;
                        if b.get(KEY) != Some(&presence(f)) {
                            bad.push(format!("{} {:?}: no plain soul presence", o.path, hof(a)));
                        }
                    }
                    Some(p) => {
                        s.exp += 1;
                        if p.get(KEYS[1]) != Some(&Nd::Bool(true)) {
                            s.eager.push(format!("{} | {} | {} | {:?}", dir_of(&o.path), crate::difficulty::extras::gyaml(a), p.get(KEYS[0]).and_then(Nd::as_str).unwrap_or(""), hof(a)));
                        }
                        let (on, terms): (String, Vec<Nd>) = old_terms(list, p).unwrap();
                        let name: String = exp_name(f, &on);
                        if b.get(KEY) != Some(&presence(&name)) {
                            bad.push(format!("{} {:?}: not the formula presence {name}", o.path, hof(a)));
                            continue;
                        }
                        let r: Option<&Nd> = exps.iter().find(|r| row_hash(r) == Some(u64::from(hn(&name))));
                        let v: Vec<Nd> = r.and_then(|r| r.get("Values")).and_then(Nd::as_arr).map(|v| v.to_vec()).unwrap_or_default();
                        if v != formula(f, terms) {
                            bad.push(format!("{name}: the formula is not soul, old, and"));
                        }
                        let old_name: &str = p.get(KEYS[0]).and_then(Nd::as_str).unwrap();
                        let neg: bool = p.get(KEYS[2]) == Some(&Nd::Bool(true));
                        let mut x: State = State::new();
                        x.v.insert(hn(f), V::B(false));
                        if truth(&db, &x, hn(&name), 0) != Some(false) {
                            bad.push(format!("{name}: shows without the soul"));
                        }
                        x.v.insert(hn(f), V::B(true));
                        let o: Option<bool> = truth(&db, &x, hn(old_name), 0).map(|b| b != neg);
                        if o.is_none() || truth(&db, &x, hn(&name), 0) != o {
                            bad.push(format!("{name}: with the soul it is not the old condition"));
                        }
                    }
                }
            }
            if n > 0 {
                s.files += 1;
                s.maps.insert(dir_of(&o.path).to_string());
            }
        }
        assert!(bad.is_empty(), "{} faults, first: {:?}", bad.len(), &bad[..bad.len().min(10)]);
        s
    }

    fn vanilla_souls(rf: &Rf, d: &Data, rows: &[Row]) -> Map<String, Map<u64, String>> {
        let all: Vec<String> = files(rf).unwrap();
        let mut m: Map<String, Map<u64, String>> = Map::new();
        for r in rows {
            let (Vd::Bound(s), Some(p)) = (&r.verdict, d.placement(&r.id).filter(|p| p.source == Src::Vanilla)) else {
                continue;
            };
            for f in all.iter().filter(|f| f.starts_with(&format!("{BANC}{}/", p.map)) && f.ends_with(EXT)) {
                m.entry(f.clone()).or_default().insert(p.hash.unwrap(), flag(s));
            }
        }
        if let Some(soul) = d.kind("Enemy_Skulltula_Gold").filter(|k| !k.soul_exempt).and_then(|k| k.soul.as_deref()) {
            let gf: String = flag(soul);
            let cd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
            for loc in cd.cat.locs.iter().filter(|l| l.kind == crate::slice::skulls::KIND) {
                for r in &loc.refs {
                    for file in &r.files {
                        m.entry(file.clone()).or_default().insert(r.hash, gf.clone());
                    }
                }
            }
        }
        m
    }

    fn with_flags(rf: &mut Rf) -> Vec<u8> {
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        crate::enemy_souls::flags::add_flags(&raw).unwrap()
    }

    fn list_of(rf: &mut Rf, outs: &[Ot]) -> By {
        By::parse(&rf.zs.decompress(&outs.iter().find(|o| o.path == LIST).unwrap().z).unwrap()).unwrap()
    }

    #[test]
    fn every_bound_vanilla_placement_reads_its_soul_and_nothing_else_in_any_map_changes() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let c: Ct = counts(&rows);
        assert!(c.bound > 0);
        let flagged: Vec<u8> = crate::zs::compress_raw(&with_flags(&mut rf), None).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(flagged.clone()) } else { None } };
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &have, d, &rows, &[]).unwrap();
        let list: By = By::parse(&with_flags(&mut rf)).unwrap();
        let built: By = list_of(&mut rf, &outs);
        let souls: Map<String, Map<u64, String>> = vanilla_souls(&rf, d, &rows);
        let base = |rf: &mut Rf, p: &str| -> Vec<u8> { rf.read_zs(p).unwrap() };
        let s: Seen = compare(&mut rf, &outs, &base, &souls, &list, &built);
        assert_eq!((s.plain, s.exp, s.files, s.maps.len()), (t.plain, t.exp, t.files, t.maps));
        let gs: usize = if d.kind("Enemy_Skulltula_Gold").is_some_and(|k| !k.soul_exempt && k.soul.is_some()) {
            crate::slice::data::Data::load().unwrap().cat.locs.iter().filter(|l| l.kind == crate::slice::skulls::KIND).map(|l| l.refs.iter().map(|r| r.files.len()).sum::<usize>()).sum()
        } else {
            0
        };
        assert_eq!(t.plain + t.exp, c.bound + gs, "each bound vanilla placement and Gold Skulltula is one actor");
        assert_eq!(t.unwritten, 0);
        assert_eq!(outs.len(), t.files + usize::from(t.formulas > 0));
        let old: By = By::parse(&with_flags(&mut rf)).unwrap();
        let (ob, nb): (&[Nd], &[Nd]) = (table(&old, "BoolExp").unwrap(), table(&built, "BoolExp").unwrap());
        assert_eq!(&nb[..ob.len()], ob, "the game's formulas are kept");
        assert_eq!(nb.len() - ob.len(), t.formulas);
        assert_eq!(table(&old, "Bool").unwrap(), table(&built, "Bool").unwrap());
        let ids: BS<&str> = rows.iter().filter(|r| matches!(r.verdict, Vd::Unbound(_))).map(|r| r.id.as_str()).collect();
        println!("PRESENCE vanilla, setting on: {} bound ({} plain, {} through {} formulas), {} unbound, {} maps, {} files, {} other actors kept", c.bound, t.plain, t.exp, t.formulas, ids.len(), t.maps, t.files, s.kept);
        println!("PRESENCE {}", note(&c, &t));
        let names: BS<&str> = s.eager.iter().filter_map(|l| l.split(" | ").nth(2)).collect();
        println!("NONLAZY {} actors under {} old flags (of {} formula actors)", s.eager.len(), names.len(), s.exp);
        for l in &s.eager {
            println!("NONLAZY ROW {l}");
        }
        let have2 = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        assert!(stage(&mut rf, &have2, d, &rows, &[]).is_err(), "a second patch is refused");
    }

    #[test]
    fn unbound_placements_and_the_setting_off_change_nothing() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let off: Vec<Row> = bound(d, false, &[], &[]);
        assert!(off.iter().all(|r| r.verdict == Vd::Unbound(Why::SettingOff)));
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &none, d, &off, &[]).unwrap();
        assert!(outs.is_empty());
        assert_eq!(t, Tally::default());
        let o: Opts = Opts::default();
        assert!(dm::stage_planned(&mut rf, &o, &none, "s", &[], &mut Vec::new(), &mut false, false).unwrap().is_empty());
        let mut notes: Vec<String> = Vec::new();
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, "s", &[], &mut notes, &mut false, true).unwrap();
        assert!(!on.is_empty() && notes.iter().any(|n| n.starts_with("Enemy souls: ")));
        let one: Vec<&Placement> = plan::present(d).map(|x| x.1).filter(|p| p.hash.is_some() && d.kind(&p.kind).and_then(|k| k.soul.as_deref()) != Some("Skulltula")).take(1).collect();
        let rows: Vec<Row> = bound(d, true, &[], &[]).into_iter().map(|mut r| {
            if r.id != one[0].id {
                r.verdict = Vd::Unbound(Why::NoSoul);
            }
            r
        }).collect();
        let (outs, _): (Vec<Ot>, Tally) = stage(&mut rf, &none, d, &rows, &[]).unwrap();
        let maps: Vec<&Ot> = outs.iter().filter(|o| o.path.ends_with(EXT)).collect();
        if matches!(bound(d, true, &[], &[]).iter().find(|r| r.id == one[0].id).unwrap().verdict, Vd::Bound(_)) {
            assert_eq!(maps.len(), 1, "one bound placement touches one map file");
        } else {
            assert!(outs.is_empty());
        }
    }

    #[test]
    fn a_built_seed_carries_the_full_souls_note_with_souls_on_and_none_with_souls_off() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let o: Opts = Opts::default();
        let mut off: Vec<String> = Vec::new();
        dm::stage_planned(&mut rf, &o, &none, "note", &[], &mut off, &mut false, false).unwrap();
        assert!(off.iter().all(|n| !n.contains("souls, enemies held back per soul") && !n.starts_with("Enemy souls: ")), "{off:?}");
        let mut on: Vec<String> = Vec::new();
        dm::stage_planned(&mut rf, &o, &none, "note", &[], &mut on, &mut false, true).unwrap();
        let hits: Vec<&String> = on.iter().filter(|n| n.contains("39 souls, enemies held back per soul: ")).collect();
        assert_eq!(hits.len(), 1, "{on:?}");
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let want: String = format!("gates that need two or more souls: {};", crate::difficulty::enemy_bound::multi(d, &rows));
        assert!(hits[0].starts_with("Enemy souls: ") && hits[0].contains(&want), "{} {want}", hits[0]);
        for b in &crate::enemy_souls::souls::SOULS {
            assert!(hits[0].contains(&b.flag.strip_prefix(FP).unwrap().replace('_', " ")), "{}", b.flag);
        }
    }

    fn same(a: &Nd, ad: &Add) -> bool {
        let at: [f32; 3] = [ad.pos[0] as f32, ad.pos[1] as f32, ad.pos[2] as f32];
        let Some(p) = crate::difficulty::extras::pos(a) else {
            return false;
        };
        let g: &str = crate::difficulty::extras::gyaml(a);
        if ad.behavior.as_deref() == Some("dead_hand_hands") || crate::enemy_rando::write::origin(&ad.kind) == enc::HAND {
            return (g == enc::HAND || g == enc::FINGERS) && (p[0] - at[0]).hypot(p[2] - at[2]) <= enc::RING * 1.01 && (p[1] - at[1]).abs() < 0.01;
        }
        g == ad.kind && p == at
    }

    fn on_off(mix: Mix, extra: i64, seed: &str) {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let mut o: Opts = Opts::default();
        o.mix = mix;
        o.extra = extra;
        let mut n_off: Vec<String> = Vec::new();
        let off: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut n_off, &mut false, false).unwrap();
        let mut n_on: Vec<String> = Vec::new();
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut n_on, &mut false, true).unwrap();
        assert!(!off.iter().any(|x| x.path == LIST), "the setting off writes no formula");
        let op: BS<&str> = off.iter().map(|x| x.path.as_str()).collect();
        let np: BS<&str> = on.iter().map(|x| x.path.as_str()).filter(|p| *p != LIST).collect();
        assert!(op.is_subset(&np), "every file the setting off writes is still written");
        for x in on.iter().filter(|x| !x.path.ends_with(EXT) && x.path != LIST && x.path != crate::difficulty::enemy_seals::SOUL_CHECK_PACK && crate::difficulty::gates::pack_peer(&x.path).is_none() && !x.path.starts_with("Logic/") && !x.path.starts_with("Event/EventFlow/Ootrr_SoulSeal_") && !x.path.starts_with("RSDB/") && !x.path.starts_with("Mals/")) {
            let y: &Ot = off.iter().find(|y| y.path == x.path).unwrap();
            assert!(x.z == y.z, "{}: not a map file, changed", x.path);
        }
        for x in off.iter().filter(|x| x.path.ends_with(EXT)) {
            let y: By = By::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            assert!(actors(&y).iter().all(|a| a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_none_or(|f| !f.starts_with(FP))), "{}: a soul with the setting off", x.path);
        }
        let picks: Vec<Pick> = if mix.on() { dm::picks(&o, seed, &[]).unwrap() } else { Vec::new() };
        let adds: Vec<Add> = if extra > 0 { plan::extras(seed, mix, extra, d).unwrap() } else { Vec::new() };
        let rows: Vec<Row> = bound(d, true, &picks, &adds);
        let c: Ct = counts(&rows);
        let mut souls: Map<String, Map<u64, String>> = vanilla_souls(&rf, d, &rows);
        let by: Map<&str, &str> = rows.iter().filter_map(|r| if let Vd::Bound(s) = &r.verdict { Some((r.id.as_str(), s.as_str())) } else { None }).collect();
        let offs: Map<&str, &Ot> = off.iter().map(|x| (x.path.as_str(), x)).collect();
        let base = |rf: &mut Rf, p: &str| -> Vec<u8> { match offs.get(p) {
            Some(x) => rf.zs.decompress(&x.z).unwrap(),
            None => rf.read_zs(p).unwrap(),
        } };
        let mut extra_hashes: usize = 0;
        let mut written_ids: BS<String> = BS::new();
        for x in off.iter().filter(|x| x.path.ends_with(EXT)) {
            let was: Vec<u64> = actors(&rf.read_byml(&x.path).unwrap()).iter().filter_map(hof).collect();
            let y: By = By::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            for a in actors(&y) {
                let Some(h) = hof(&a) else {
                    continue;
                };
                if was.contains(&h) {
                    continue;
                }
                let Some(add) = adds.iter().find(|ad| same(&a, ad)) else {
                    continue;
                };
                if let Some(s) = by.get(add.id.as_str()) {
                    souls.entry(x.path.clone()).or_default().insert(h, flag(s));
                    written_ids.insert(add.id.clone());
                    extra_hashes += 1;
                }
            }
        }
        let list: By = rf.read_byml(LIST).unwrap();
        let mut flagged: By = if on.iter().any(|x| x.path == LIST) { list_of(&mut rf, &on) } else { list.clone() };
        crate::ap::saved::add_bools(&mut flagged, &crate::enemy_souls::souls::flags(true)).unwrap();
        let s: Seen = compare(&mut rf, &on, &base, &souls, &list, &flagged);
        let note: &String = n_on.iter().find(|n| n.starts_with("Enemy souls: ")).unwrap();
        println!("PRESENCE {mix:?} extra {extra} seed {seed}: {} picks, {} adds, {} bound, {} actors given a plain presence, {} a formula, {} maps, {} files, {} extra actors matched by kind and point, {} other actors kept", picks.len(), adds.len(), c.bound, s.plain, s.exp, s.maps.len(), s.files, extra_hashes, s.kept);
        println!("PRESENCE {note}");
        assert!(s.plain + s.exp > 0);
        let skipped: usize = rows.iter().filter(|r| matches!(r.verdict, Vd::Bound(_))).filter(|r| adds.iter().any(|a| a.id == r.id) && !written_ids.contains(&r.id)).count();
        assert!(note.contains(&format!("{skipped} extra placements not written")), "unwritten bound extras mismatch ({skipped}): {note}");
        assert!(note.contains(&format!("{} enemies wait for their soul", s.plain + s.exp)), "the note counts every changed actor: {note}");
        assert_eq!(n_on.iter().filter(|n| !n.starts_with("Enemy souls: ") && !n.starts_with("Enemy soul seals: ") && !n.starts_with("Enemy soul shutters: ")).cloned().collect::<Vec<String>>(), n_off);
    }

    fn gate_set(mix: Mix, seed: &str) -> (usize, usize) {
        let Some(mut rf) = game() else {
            return (0, 0);
        };
        let d: &Data = data().unwrap();
        let mut o: Opts = Opts::default();
        o.gates = true;
        o.mix = mix;
        let base: Vec<Pick> = if mix.on() { dm::picks(&o, seed, &[]).unwrap() } else { Vec::new() };
        let gate: Vec<Pick> = dm::gate_picks(&o, seed, &base).unwrap();
        let want: BS<String> = crate::slice::enemy_rules::souled(d, &gate).into_keys().filter(|k| d.placement(k).is_some_and(|p| p.source != Src::Vanilla)).collect();
        assert!(!want.is_empty());
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut Vec::new(), &mut false, true).unwrap();
        let ov: Map<String, String> = gate.iter().filter(|p| p.from != p.to).map(|p| (p.id.clone(), p.to.clone())).collect();
        let (_, puts): (Vec<Ot>, Vec<Put>) = crate::difficulty::gates::stage_with_puts(&mut rf, &none, &o.gate_list(), &ov).unwrap();
        let mut got: BS<String> = BS::new();
        for x in &puts {
            let f: &Ot = on.iter().find(|y| y.path == x.file).unwrap();
            let y: By = By::parse(&rf.zs.decompress(&f.z).unwrap()).unwrap();
            for a in actors(&y).iter().filter(|a| hof(a).is_some_and(|h| x.hashes.contains(&h))) {
                if a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_some_and(|n| n.starts_with(FP)) {
                    got.insert(x.id.clone());
                }
            }
        }
        let left: Vec<&String> = want.difference(&got).collect();
        println!("GATE SOULS {mix:?} {seed}: logic binds {}, build writes {}", want.len(), got.len());
        assert!(left.is_empty(), "the logic binds {left:?} but the build writes no soul for it");
        assert_eq!(got, want, "the guards the logic asks a soul for are the guards the build gives one");
        (want.len(), got.len())
    }

    #[test]
    fn every_enemy_gate_guard_the_logic_binds_is_written_with_its_soul() {
        let (a, _): (usize, usize) = gate_set(Mix::PureRandom, "souls-guards-1");
        let (b, _): (usize, usize) = gate_set(Opts::default().mix, "souls-guards-2");
        println!("GATE SOULS counts {a} {b}");
    }

    #[test]
    fn swapped_and_extra_enemies_take_the_soul_of_their_final_kind_and_only_their_presence_changes() {
        on_off(Mix::PureRandom, 100, "souls-09");
    }
}
