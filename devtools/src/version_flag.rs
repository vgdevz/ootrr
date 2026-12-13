use std::collections::{BTreeMap as BM, BTreeSet as BS};

use ootrr_core::byml::Byml;
use ootrr_core::error::{Error, Res};
use ootrr_core::flow_sim::db::{Db, Tok, Ty};
use ootrr_core::json::{Json, parse};

use crate::audit_facts::NOT_READ;
use crate::files::Files;
use crate::versions::Groups;

const DIR: &str = "GameData";
const STEM: &str = "GameDataList.Product.";
const TAIL: &str = ".byml.zs";
const NAMES: &str = include_str!("../../data/flags.json");
const ENTRANCES: &str = include_str!("../../data/entrances.json");
const FIELD: &str = "IsAlternativeGameDataBool";
const SUFFIX: &str = "_Alternative";
const DEPTH: u8 = 8;
pub const PRESENT: &str = "present";
pub const ABSENT: &str = "absent";

pub struct Door {
    pub name: String,
    pub hash: String,
    pub map: String,
    pub flag: String,
    pub to: Vec<String>,
}

enum T {
    Leaf(String),
    Not(Box<T>),
    Bin(&'static str, Box<T>, Box<T>),
}

pub struct Pick {
    pub file: Option<String>,
    pub found: Vec<String>,
}

fn revision(path: &str) -> Option<u64> {
    path.rsplit('/').next()?.strip_prefix(STEM)?.strip_suffix(TAIL)?.parse::<u64>().ok()
}

pub fn newest(all: &[String]) -> Pick {
    let mut found: Vec<(u64, String)> = all.iter().filter_map(|p| Some((revision(p)?, p.clone()))).collect();
    found.sort();
    Pick { file: found.last().map(|f| f.1.clone()), found: found.into_iter().map(|f| f.1).collect() }
}

fn told(p: &Pick, why: &str) -> Json {
    let note: String = match (&p.file, p.found.len()) {
        (None, _) => NOT_READ.to_string(),
        (Some(f), 1) => format!("the one list the game has: {f}"),
        (Some(f), n) => format!("the game has {n} lists and the newest is read: {f}"),
    };
    Json::obj().with("file", p.file.as_deref().map(Json::from).unwrap_or(Json::Null)).with("found", Json::strs(p.found.iter().map(String::as_str))).with("note", note.as_str().into()).with("why", why.into())
}

pub fn load(fs: &mut Files) -> (Res<Db>, Json) {
    let listed: Res<Vec<String>> = fs.list(DIR);
    if let Err(e) = &listed {
        let why: String = format!("the game's GameData folder can't be listed: {e}");
        return (Err(Error::Msg(why.clone())), told(&newest(&[]), &why));
    }
    let pick: Pick = newest(&listed.unwrap_or_default());
    let Some(file) = pick.file.clone() else {
        let why: &str = "the game has no GameData/GameDataList.Product.<number>.byml.zs";
        return (Err(Error::Msg(why.to_string())), told(&pick, why));
    };
    let got: Res<Db> = fs.read_zs(&file).and_then(|b| Byml::parse(&b)).and_then(|y| Db::from_list(&y)).and_then(|mut db| {
        db.add_names(&parse(NAMES)?);
        Ok(db)
    });
    let why: String = got.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
    (got, told(&pick, &why))
}

pub fn doors() -> Res<Vec<Door>> {
    let j: Json = parse(ENTRANCES)?;
    let text = |e: &Json, k: &str| e.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    let all: Vec<Door> = j
        .get("entrances")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .map(|e| Door { name: text(e, "name"), hash: text(e, "hash"), map: text(e, "map"), flag: e.get("extra").map(|x| text(x, FIELD)).unwrap_or_default(), to: vec![text(e, "adult"), text(e, "child")] })
        .filter(|d| !d.flag.is_empty())
        .collect();
    Ok(all)
}

const TOO_DEEP: &str = "a formula inside a formula nests deeper than 8";

fn pop(s: &mut Vec<T>) -> Result<T, String> {
    s.pop().ok_or_else(|| "a formula takes more terms than it has".to_string())
}

fn tree(db: &Db, h: u32, open: bool, d: u8, seen: &mut BS<String>) -> Result<T, String> {
    seen.insert(db.name(h));
    let Some(f) = db.defs.get(&h).filter(|f| f.ty == Ty::Exp) else {
        return Ok(T::Leaf(db.name(h)));
    };
    let mut s: Vec<T> = Vec::new();
    let mut i: usize = 0;
    while i < f.exp.len() {
        let k: &Tok = &f.exp[i];
        match k.op {
            0 => {
                seen.insert(db.name(k.a));
                s.push(T::Leaf(db.name(k.a)));
            }
            10 if open && d >= DEPTH => return Err(TOO_DEEP.to_string()),
            10 if open => s.push(tree(db, k.a, open, d + 1, seen)?),
            10 => {
                seen.insert(db.name(k.a));
                s.push(T::Leaf(db.name(k.a)));
            }
            3 | 4 => {
                let b: T = pop(&mut s)?;
                let a: T = pop(&mut s)?;
                s.push(T::Bin(if k.op == 3 { "AND" } else { "OR" }, Box::new(a), Box::new(b)));
            }
            5 => {
                let a: T = pop(&mut s)?;
                s.push(T::Not(Box::new(a)));
            }
            1 | 11 | 12 | 15 | 18 | 19 => {
                i += 1;
                let c: Tok = *f.exp.get(i).ok_or_else(|| format!("a comparison of {} has no value", db.name(k.a)))?;
                let rhs: String = if c.op == 2 { db.enum_name(k.a, c.a) } else { (c.a as i32).to_string() };
                seen.insert(db.name(k.a));
                s.push(T::Leaf(format!("op {} {} op {} {}", k.op, db.name(k.a), c.op, rhs)));
            }
            n => return Err(format!("a formula of {} has the operator {n}, which is not read", db.name(h))),
        }
        i += 1;
    }
    let out: T = pop(&mut s)?;
    if s.is_empty() { Ok(out) } else { Err(format!("a formula of {} leaves {} terms unused", db.name(h), s.len())) }
}

fn show(t: &T, parent: Option<&str>) -> String {
    match t {
        T::Leaf(s) => s.clone(),
        T::Not(a) => format!("NOT {}", show(a, Some("NOT"))),
        T::Bin(o, a, b) => {
            let s: String = format!("{} {o} {}", show(a, Some(o)), show(b, Some(o)));
            if parent.is_some_and(|p| p != *o) { format!("({s})") } else { s }
        }
    }
}

pub fn formula(db: &Db, flag: &str, open: bool) -> (String, Vec<String>) {
    let mut seen: BS<String> = BS::new();
    let Ok(t) = tree(db, ootrr_core::flags::hash_name(flag), open, 0, &mut seen) else {
        return (NOT_READ.to_string(), Vec::new());
    };
    seen.remove(flag);
    (show(&t, None), seen.into_iter().collect())
}

fn known(db: &Db, flag: &str) -> bool {
    db.defs.get(&ootrr_core::flags::hash_name(flag)).is_some_and(|f| f.ty == Ty::Exp)
}

pub fn when(map: &str) -> &'static str {
    if map.ends_with(SUFFIX) { PRESENT } else { ABSENT }
}

fn flag_of(maps: &[String], doors: &[Door]) -> (BS<String>, Vec<usize>) {
    let at: Vec<usize> = (0..doors.len()).filter(|i| doors[*i].to.iter().any(|t| maps.contains(t))).collect();
    (at.iter().map(|i| doors[*i].flag.clone()).collect(), at)
}

pub fn of_groups(groups: &Groups, doors: &[Door], db: Option<&Db>) -> (BM<String, Json>, Json) {
    let mut per: BM<String, Json> = BM::new();
    let mut sum: Vec<Json> = Vec::new();
    for ((area, age), maps) in groups {
        let (flags, at): (BS<String>, Vec<usize>) = flag_of(maps, doors);
        if flags.is_empty() {
            continue;
        }
        let name: String = flags.iter().cloned().collect::<Vec<String>>().join(" / ");
        let one: Option<&Db> = db.filter(|d| flags.len() == 1 && known(d, &name));
        let (text, open, uses): (String, String, Vec<String>) = match one {
            Some(d) => {
                let (a, _): (String, Vec<String>) = formula(d, &name, false);
                let (b, u): (String, Vec<String>) = formula(d, &name, true);
                (a, b, u)
            }
            None => (NOT_READ.to_string(), NOT_READ.to_string(), Vec::new()),
        };
        for m in maps {
            per.insert(m.clone(), Json::obj().with("name", name.as_str().into()).with("formula", text.as_str().into()).with("when", when(m).into()));
        }
        let by: Vec<Json> = at.iter().map(|i| Json::obj().with("name", doors[*i].name.as_str().into()).with("hash", doors[*i].hash.as_str().into()).with("map", doors[*i].map.as_str().into())).collect();
        sum.push(
            Json::obj()
                .with("area", area.as_str().into())
                .with("age", (*age).into())
                .with("maps", Json::strs(maps.iter().map(String::as_str)))
                .with("flag", name.as_str().into())
                .with("formula", text.as_str().into())
                .with("opened", open.as_str().into())
                .with("names_in_it", Json::strs(uses.iter().map(String::as_str)))
                .with("doors", Json::Arr(by)),
        );
    }
    (per, Json::Arr(sum))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::flow_sim::db::Def;
    use ootrr_core::flow_sim::state::V;
    use ootrr_core::flags::hash_name;

    fn bool_flag() -> Def {
        Def { ty: Ty::Bool, dv: V::B(false), vals: Vec::new(), exp: Vec::new() }
    }

    fn exp(t: &[(i32, &str)]) -> Def {
        Def { ty: Ty::Exp, dv: V::B(false), vals: Vec::new(), exp: t.iter().map(|(o, n)| Tok { op: *o, a: if *n == "" { 0 } else { hash_name(n) }, b: 0 }).collect() }
    }

    fn made_up() -> Db {
        Db::from_defs(vec![
            ("Kid", bool_flag()),
            ("Temple", bool_flag()),
            ("Done", exp(&[(0, "Temple"), (5, "")])),
            ("Late", exp(&[(0, "Kid"), (5, ""), (10, "Done"), (3, "")])),
            ("Odd", exp(&[(7, "")])),
            ("Either", exp(&[(0, "Kid"), (0, "Temple"), (4, ""), (0, "Temple"), (3, "")])),
        ])
    }

    fn doors() -> Vec<Door> {
        let d = |n: &str, f: &str, to: &str| Door { name: n.into(), hash: "1".into(), map: "Src".into(), flag: f.into(), to: vec![to.into(), String::new()] };
        vec![d("a", "Late", "Town_Adult"), d("b", "Late", "Town_Adult"), d("c", "Other", "Far_Adult")]
    }

    #[test]
    fn the_newest_list_is_the_one_with_the_largest_number_and_none_or_several_is_told() {
        let l = |n: &[&str]| newest(&n.iter().map(|s| s.to_string()).collect::<Vec<String>>());
        let one: Pick = l(&["GameData/GameDataList.Product.110.byml.zs", "GameData/GameDataList.Product.110.revision.txt", "GameData/Other.byml.zs"]);
        assert_eq!((one.file.as_deref(), one.found.len()), (Some("GameData/GameDataList.Product.110.byml.zs"), 1));
        assert!(told(&one, "").get("note").and_then(Json::as_str).is_some_and(|n| n.starts_with("the one list")));
        let many: Pick = l(&["GameData/GameDataList.Product.9.byml.zs", "GameData/GameDataList.Product.120.byml.zs", "GameData/GameDataList.Product.110.byml.zs", "GameData/GameDataList.Product.x.byml.zs"]);
        assert_eq!((many.file.as_deref(), many.found.len()), (Some("GameData/GameDataList.Product.120.byml.zs"), 3));
        assert!(told(&many, "").get("note").and_then(Json::as_str).is_some_and(|n| n.contains("3 lists") && n.contains("120")));
        let none: Pick = l(&["GameData/Other.byml.zs"]);
        assert!(none.file.is_none() && none.found.is_empty());
        assert_eq!(told(&none, "x").get("note").and_then(Json::as_str), Some(NOT_READ));
    }

    #[test]
    fn a_formula_is_read_from_its_postfix_terms_and_nested_formulas_open_only_when_asked() {
        let db: Db = made_up();
        assert_eq!(formula(&db, "Late", false).0, "NOT Kid AND Done");
        assert_eq!(formula(&db, "Odd", false), (NOT_READ.to_string(), Vec::new()));
        let (open, uses): (String, Vec<String>) = formula(&db, "Late", true);
        assert_eq!(open, "NOT Kid AND NOT Temple");
        assert_eq!(uses, ["Done", "Kid", "Temple"]);
        assert_eq!(formula(&db, "Either", false).0, "(Kid OR Temple) AND Temple");
        assert_eq!(formula(&db, "Temple", false).0, "Temple");
    }

    #[test]
    fn a_formula_with_an_operator_not_read_terms_left_over_or_missing_or_nested_too_deep_is_not_read() {
        let chain: Vec<(&str, Def)> = vec![
            ("Kid", bool_flag()),
            ("Temple", bool_flag()),
            ("Left", exp(&[(0, "Kid"), (0, "Temple")])),
            ("Under", exp(&[(0, "Kid"), (3, "")])),
            ("Odd", exp(&[(0, "Kid"), (0, "Temple"), (7, "")])),
            ("F0", exp(&[(0, "Kid")])),
            ("F1", exp(&[(10, "F0")])),
            ("F2", exp(&[(10, "F1")])),
            ("F3", exp(&[(10, "F2")])),
            ("F4", exp(&[(10, "F3")])),
            ("F5", exp(&[(10, "F4")])),
            ("F6", exp(&[(10, "F5")])),
            ("F7", exp(&[(10, "F6")])),
            ("F8", exp(&[(10, "F7")])),
            ("F9", exp(&[(10, "F8")])),
            ("F10", exp(&[(10, "F9")])),
        ];
        let db: Db = Db::from_defs(chain);
        for n in ["Left", "Under", "Odd"] {
            assert_eq!(formula(&db, n, false).0, NOT_READ, "{n}");
        }
        assert_eq!(formula(&db, "F8", true).0, "Kid");
        assert_eq!(formula(&db, "F10", true).0, NOT_READ);
        assert_eq!(formula(&db, "F10", false).0, "F9");
    }

    #[test]
    fn the_door_flag_of_a_group_is_the_one_its_doors_carry_and_the_version_map_is_the_one_that_has_it() {
        let db: Db = made_up();
        let mut g: Groups = Groups::new();
        g.insert(("Town".into(), "adult"), vec!["Town_Adult".into(), "Town_Adult_Alternative".into()]);
        g.insert(("Lone".into(), "adult"), vec!["Lone_Adult".into(), "Lone_Adult_Alternative".into()]);
        let (per, sum): (BM<String, Json>, Json) = of_groups(&g, &doors(), Some(&db));
        let s = |m: &str, k: &str| per[m].get(k).and_then(Json::as_str).unwrap_or("").to_string();
        assert_eq!((s("Town_Adult", "name"), s("Town_Adult", "when"), s("Town_Adult_Alternative", "when")), ("Late".to_string(), "absent".to_string(), "present".to_string()));
        assert_eq!(s("Town_Adult", "formula"), "NOT Kid AND Done");
        assert!(!per.contains_key("Lone_Adult"));
        assert_eq!(sum.as_arr().map(|a| a.len()), Some(1));
        assert_eq!(sum.as_arr().and_then(|a| a[0].get("doors")).and_then(Json::as_arr).map(|a| a.len()), Some(2));
    }

    #[test]
    fn a_game_list_that_can_t_be_read_or_lacks_the_flag_says_not_read_and_keeps_the_name() {
        let mut g: Groups = Groups::new();
        g.insert(("Town".into(), "adult"), vec!["Town_Adult".into(), "Town_Adult_Alternative".into()]);
        for db in [None, Some(&Db::default())] {
            let (per, _): (BM<String, Json>, Json) = of_groups(&g, &doors(), db);
            let j: &Json = &per["Town_Adult_Alternative"];
            assert_eq!((j.get("name").and_then(Json::as_str), j.get("formula").and_then(Json::as_str), j.get("when").and_then(Json::as_str)), (Some("Late"), Some(NOT_READ), Some(PRESENT)));
        }
    }

    #[test]
    fn the_game_s_kakariko_and_zora_s_domain_flags_are_read_from_its_list() {
        let Ok(root) = std::env::var(crate::opts::ENV) else {
            return;
        };
        let mut fs: Files = Files::folder(std::path::Path::new(&root)).unwrap();
        let (got, info): (Res<Db>, Json) = load(&mut fs);
        let db: Db = got.unwrap();
        assert!(info.get("file").and_then(Json::as_str).is_some_and(|f| f.contains("GameDataList.Product.")));
        let k: (String, Vec<String>) = formula(&db, "Sequence_IsAlternative_KakarikoAdult", false);
        assert_eq!(k.0, "NOT Sequence_IsChildhood AND SageOfShadow_Kakariko_Burning");
        let (open, uses): (String, Vec<String>) = formula(&db, "Sequence_IsAlternative_KakarikoAdult", true);
        for n in ["SageOfForest_IsCompleted_Exp", "SageOfFire_IsCompleted_Exp", "SageOfWater_IsCompleted_Exp"] {
            assert!(uses.iter().any(|u| u == n), "{n} {uses:?}");
        }
        assert_eq!(open.matches(" AND ").count(), 3, "{open}");
        assert_eq!(formula(&db, "Sequence_IsAlternative_ZoraDomainAdult", false).0, "NOT Sequence_IsChildhood AND SageOfWater_IsCompleted_Exp");
        assert!(formula(&db, "Sequence_IsAlternative_ZoraDomainAdult", true).0.contains("op 1 "));
    }
}
