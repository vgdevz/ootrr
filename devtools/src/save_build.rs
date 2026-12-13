use std::collections::{BTreeSet as BS, HashMap as HM, HashSet as HS};
use std::fs;
use std::path::{Component as C, Path as P, PathBuf as PB};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use ootrr_core::error::{Error, Res};
use ootrr_core::flags::{self, Body, Flag, FlagList, KEYED, hash_name};
use ootrr_core::json::{self, Json};
use ootrr_core::save::{Save, Val, parse, write};

use crate::cli::{Ask, No, Said, said};
use crate::opts::Opts;

const FLAGS_JSON: &str = include_str!("../../data/flags.json");
const BANC: &str = "Sequence_CurrentBanc";
const BANC_SHORT: u32 = 0x4a6b_db7d;
const CHILD: &str = "Sequence_IsChildhood";
const POS_ROWS: [&str; 2] = ["PlayerStatus.SavePos", "Player_Pos_For_Map"];
const POS_SHORT: u32 = 0x8773_f02d;
const RAD_Y: &str = "PlayerStatus.SavePosRadY";
const MAP_ROT: &str = "Player_Rot_For_Map";

const KEYS: [&str; 21] = [
    "recipe_version",
    "name",
    "note",
    "base",
    "age",
    "map",
    "pos",
    "yaw",
    "measured",
    "hearts",
    "max_hearts",
    "magic",
    "max_magic",
    "rupees",
    "clear",
    "items",
    "ammo",
    "worn",
    "flags",
    "steps",
    "forget_keys",
];

const NOT_HELD: [(&str, &str); 4] = [
    ("time", "the save has no time-of-day row: use the bridge time command after the load"),
    ("entrance", "the save has no entrance row: give a measured pos"),
    ("spawn", "the save has no spawn row: give a measured pos"),
    ("bottles", "a bottle's contents are not written by this tool"),
];

const BAGS: [&str; 3] = ["Small", "Medium", "Large"];

const EXPANSIONS: [(&str, Option<&str>, &str, [i32; 3]); 6] = [
    ("Bomb", Some("Item_Bomb"), "Item_BombBag_", [20, 30, 40]),
    ("Arrow", Some("Item_Arrow_Normal"), "Item_Quiver_", [30, 40, 50]),
    ("DekuSeed", Some("Item_DekuSeed"), "Item_BulletBag_", [30, 40, 50]),
    ("DekuNut", Some("Item_DekuNut"), "Item_NutBag_", [20, 30, 40]),
    ("DekuStick", Some("Item_DekuStick"), "Item_StickBag_", [10, 20, 30]),
    ("Rupee", None, "Item_Wallet_", [200, 500, 1000]),
];

const GEAR_BASE: [&str; 23] = [
    "Item_Bomb",
    "Item_Bombchu",
    "Item_Boomerang",
    "Item_DekuNut",
    "Item_DekuSeed",
    "Item_DekuStick",
    "Item_DinFire",
    "Item_Hammer",
    "Item_Hookshot",
    "Item_Longshot",
    "Item_Arrow_Fire",
    "Item_Arrow_Ice",
    "Item_Arrow_Light",
    "Item_Arrow_Normal",
    "Weapon_Range_Bow",
    "Weapon_Range_SlingShot",
    "Weapon_Shield_Deku",
    "Weapon_Shield_Hylian",
    "Weapon_Shield_Mirror",
    "Weapon_Sword_Biggoron",
    "Weapon_Sword_Giant",
    "Weapon_Sword_Kokiri",
    "Weapon_Sword_Master",
];

const STRENGTH: [(&str, &str); 3] = [
    ("Armor_Child_Gauntlet_Goron", "Low"),
    ("Armor_Adult_Gauntlet_Silver", "Middle"),
    ("Armor_Adult_Gauntlet_Gold", "High"),
];

const SCALES: [(&str, f32); 2] = [("Item_Scale_Silver", 6.0), ("Item_Scale_Gold", 9.0)];

const OCARINAS: [&str; 2] = ["Item_Ocarina_Fairy", "Item_Ocarina_Time"];

const BOTTLES: [&str; 5] = ["BottleA", "BottleB", "BottleC", "BottleD", "BottleE"];

const CHILD_ONLY: [&str; 4] = ["SlingShot", "DekuNut", "DekuStick", "Boomerang"];

const MANAGED: [&str; 3] = ["IsGet.", "PouchData.", "PlayerStatus."];

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);
static FLAGS_CACHE: OnceLock<Result<FlagList, String>> = OnceLock::new();

#[derive(Debug)]
pub struct Built {
    pub out: String,
    pub map: String,
    pub age: String,
    pub forgot_keys: usize,
    pub bytes: usize,
}

pub fn flag_list() -> Res<&'static FlagList> {
    let res: &Result<FlagList, String> = FLAGS_CACHE.get_or_init(|| {
        let j: Json = json::parse_with(
            FLAGS_JSON,
            &json::Limits {
                depth: 64,
                bytes: 64 << 20,
            },
        )
        .map_err(|e| e.to_string())?;
        flags::from_json(&j).map_err(|e| e.to_string())
    });
    res.as_ref().map_err(|e| Error::Msg(e.clone()))
}

fn msg(s: impl Into<String>) -> Error {
    Error::Msg(s.into())
}

fn as_num(j: &Json) -> Option<f64> {
    match j {
        Json::Int(n) => Some(*n as f64),
        Json::Num(f) if f.is_finite() => Some(*f),
        _ => None,
    }
}

fn set_req(s: &mut Save, h: u32, name: &str, v: Val) -> Res<()> {
    if s.row(h).is_none() {
        return Err(msg(format!(
            "the base save has no row for {name} (new rows cannot be added): pick another base"
        )));
    }
    s.set(h, &v).map_err(|e| msg(format!("{name}: {e}")))
}

fn set_opt(s: &mut Save, h: u32, name: &str, v: Val) -> Res<()> {
    if s.row(h).is_none() {
        return Ok(());
    }
    s.set(h, &v).map_err(|e| msg(format!("{name}: {e}")))
}

fn row_str(s: &Save, h: u32) -> String {
    match s.get(h) {
        Some(Val::Str(t)) => t,
        _ => String::new(),
    }
}

fn row_int(s: &Save, h: u32, name: &str) -> Res<i32> {
    match s.get(h) {
        Some(Val::Int(n)) => Ok(n),
        Some(_) => Err(msg(format!("{name}: expected Int row in base save"))),
        None => Err(msg(format!("the base save has no row for {name}"))),
    }
}

fn gear_items() -> Vec<String> {
    let mut out: Vec<String> = GEAR_BASE.iter().map(|s| (*s).to_string()).collect();
    for (_, _, bag, _) in EXPANSIONS {
        if bag != "Item_Wallet_" {
            for tier in BAGS {
                out.push(format!("{bag}{tier}"));
            }
        }
    }
    out
}

fn cap_for(n: &str, own: &HM<String, bool>) -> Option<i32> {
    if n == "Item_Bombchu" {
        return Some(50);
    }
    for (_, ammo, bag, caps) in EXPANSIONS {
        if ammo == Some(n) {
            let mut top: i32 = 0;
            for (i, tier) in BAGS.iter().enumerate() {
                if own.get(&format!("{bag}{tier}")).copied().unwrap_or(false) {
                    top = top.max(caps[i]);
                }
            }
            return Some(top);
        }
    }
    None
}

fn bag_prefix_of(n: &str) -> &'static str {
    for (_, ammo, bag, _) in EXPANSIONS {
        if ammo == Some(n) {
            return bag;
        }
    }
    ""
}

fn ammo_names() -> String {
    let mut names: Vec<&str> = EXPANSIONS.iter().filter_map(|e| e.1).collect();
    names.push("Item_Bombchu");
    names.join(", ")
}

fn strip_tail_suffix(t: &str) -> Option<(&str, Option<&'static str>)> {
    if let Some(i) = t.rfind('+') {
        let d: &str = &t[i + 1..];
        if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) {
            return Some((&t[..i], None));
        }
    }
    for tag in ["_Static", "_Dynamic"] {
        if let Some(stem) = t.strip_suffix(tag) {
            return Some((stem, None));
        }
        if let Some(i) = t.rfind('-') {
            let d: &str = &t[i + 1..];
            if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
                && let Some(stem) = t[..i].strip_suffix(tag)
            {
                return Some((stem, None));
            }
        }
    }
    if let Some(stem) = t.strip_suffix("_Alternative") {
        return Some((stem, None));
    }
    if let Some(stem) = t.strip_suffix("_Child") {
        return Some((stem, Some("Child")));
    }
    if let Some(stem) = t.strip_suffix("_Adult") {
        return Some((stem, Some("Adult")));
    }
    None
}

pub fn key_where(name: Option<&str>) -> (Option<&str>, Option<&'static str>) {
    let Some(n) = name else {
        return (None, None);
    };
    let Some((_, mut t)) = n.rsplit_once('@') else {
        return (None, None);
    };
    let mut age: Option<&'static str> = None;
    while let Some((rest, found_age)) = strip_tail_suffix(t) {
        if age.is_none() && found_age.is_some() {
            age = found_age;
        }
        t = rest;
    }
    (Some(t), age)
}

fn forget_keys_set(want: Option<&Json>, s: &Save, l: &FlagList) -> Res<BS<u64>> {
    let sel: Vec<String> = match want {
        None | Some(Json::Null) | Some(Json::Bool(false)) => return Ok(BS::new()),
        Some(Json::Str(x)) if x.is_empty() => return Ok(BS::new()),
        Some(Json::Arr(a)) if a.is_empty() => return Ok(BS::new()),
        Some(Json::Str(x)) => x.split(',').map(|p| p.trim().to_string()).collect(),
        Some(Json::Arr(a)) => {
            let mut out: Vec<String> = Vec::with_capacity(a.len());
            for v in a {
                let Some(x) = v.as_str() else {
                    return Err(msg(
                        "forget_keys is 'all' or map names (HyruleField, HyruleField_Child, unnamed)",
                    ));
                };
                out.push(x.trim().to_string());
            }
            out
        }
        _ => {
            return Err(msg(
                "forget_keys is 'all' or map names (HyruleField, HyruleField_Child, unnamed)",
            ));
        }
    };
    if sel.is_empty() || sel.iter().any(|x| x.is_empty()) {
        return Err(msg(
            "forget_keys is 'all' or map names (HyruleField, HyruleField_Child, unnamed)",
        ));
    }
    if sel.len() == 1 && sel[0].eq_ignore_ascii_case("all") {
        return Ok(s.keys.iter().copied().collect());
    }
    if sel.iter().any(|x| x.eq_ignore_ascii_case("all")) {
        return Err(msg("forget_keys: 'all' stands alone, not with maps"));
    }
    let mut rows: Vec<(u64, &str, Option<&'static str>)> = Vec::with_capacity(s.keys.len());
    let mut have: BS<String> = BS::new();
    for k in &s.keys {
        let nm: Option<&str> = l.by_hash(*k).filter(|f| f.ty == KEYED).and_then(|f| f.name.as_deref());
        let (stem, age): (Option<&str>, Option<&'static str>) = key_where(nm);
        let stem_str: &str = stem.unwrap_or("unnamed");
        have.insert(stem_str.to_string());
        if let Some(a) = age {
            have.insert(format!("{stem_str}_{a}"));
        }
        rows.push((*k, stem_str, age));
    }
    let have_text: String = if have.is_empty() {
        "none".to_string()
    } else {
        have.iter().cloned().collect::<Vec<String>>().join(", ")
    };
    let mut out: BS<u64> = BS::new();
    for x in &sel {
        let mut hit: Vec<u64> = Vec::new();
        for (k, stem, age) in &rows {
            let match_stem: bool = x.eq_ignore_ascii_case(stem);
            let match_age: bool = age.is_some_and(|a| x.eq_ignore_ascii_case(&format!("{stem}_{a}")));
            if match_stem || match_age {
                hit.push(*k);
            }
        }
        if hit.is_empty() {
            return Err(msg(format!(
                "forget_keys: the base has no key for map '{x}' (it has: {have_text})"
            )));
        }
        out.extend(hit);
    }
    Ok(out)
}

fn validate_top_keys(obj: &[(String, Json)]) -> Res<()> {
    for (k, v) in obj {
        if let Some((_, why)) = NOT_HELD.iter().find(|x| x.0 == k) {
            return Err(msg(format!("'{k}': {why}")));
        }
        if !KEYS.contains(&k.as_str()) {
            return Err(msg(format!(
                "unknown recipe key '{k}' (known: {})",
                KEYS.join(", ")
            )));
        }
        if k == "recipe_version" && *v != Json::Int(1) {
            return Err(msg("unsupported recipe_version: expected 1"));
        }
        if matches!(k.as_str(), "name" | "note" | "base" | "measured")
            && !matches!(v, Json::Str(_) | Json::Null)
        {
            return Err(msg(format!("{k} must be a string or null")));
        }
    }
    Ok(())
}

fn validate_place(rec: &Json) -> Res<(String, String, [f32; 3], Option<f64>)> {
    let mut bad: Vec<String> = Vec::new();
    let age_opt: Option<&str> = match rec.get("age") {
        None => {
            bad.push("age must be child or adult (missing)".to_string());
            None
        }
        Some(Json::Str(a)) if a == "child" || a == "adult" => Some(a.as_str()),
        Some(_) => {
            bad.push("age must be child or adult".to_string());
            None
        }
    };
    let map_opt: Option<&str> = match rec.get("map") {
        None => {
            bad.push("map is missing".to_string());
            None
        }
        Some(Json::Str(m)) if !m.is_empty() && m.len() < 64 => Some(m.as_str()),
        Some(Json::Str(m)) if m.len() >= 64 => {
            bad.push("map name is too long (must be under 64 bytes)".to_string());
            None
        }
        Some(_) => {
            bad.push("map must be a non-empty string".to_string());
            None
        }
    };
    let pos_opt: Option<[f32; 3]> = match rec.get("pos") {
        None => {
            bad.push("pos must be [x, y, z] (missing)".to_string());
            None
        }
        Some(Json::Arr(a)) if a.len() == 3 => {
            let mut nums: [f32; 3] = [0.0; 3];
            let mut ok: bool = true;
            for (i, x) in a.iter().enumerate() {
                match as_num(x) {
                    Some(v) => nums[i] = v as f32,
                    None => ok = false,
                }
            }
            if ok {
                Some(nums)
            } else {
                bad.push("pos must be [x, y, z]".to_string());
                None
            }
        }
        Some(_) => {
            bad.push("pos must be [x, y, z]".to_string());
            None
        }
    };
    if !bad.is_empty() {
        return Err(msg(bad.join(", ")));
    }
    let yaw: Option<f64> = match rec.get("yaw") {
        None | Some(Json::Null) => None,
        Some(v) => match as_num(v) {
            Some(y) => Some(y),
            None => return Err(msg("yaw must be a finite number in degrees")),
        },
    };
    let (Some(age), Some(map), Some(pos)): (Option<&str>, Option<&str>, Option<[f32; 3]>) = (age_opt, map_opt, pos_opt) else {
        return Err(msg("invalid place fields"));
    };
    Ok((age.to_string(), map.to_string(), pos, yaw))
}

fn parse_str_list(v: Option<&Json>, field: &str) -> Res<Vec<String>> {
    match v {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(Json::Arr(a)) => {
            let mut out: Vec<String> = Vec::with_capacity(a.len());
            for x in a {
                let Some(s) = x.as_str() else {
                    return Err(msg(format!("{field} must be a list of strings")));
                };
                out.push(s.to_string());
            }
            Ok(out)
        }
        Some(_) => Err(msg(format!("{field} must be a list of strings"))),
    }
}

fn parse_clear(v: Option<&Json>) -> Res<(bool, Vec<String>)> {
    match v {
        None | Some(Json::Null) => Ok((false, Vec::new())),
        Some(Json::Str(s)) if s == "gear" => Ok((true, gear_items())),
        Some(Json::Arr(_)) => Ok((false, parse_str_list(v, "clear")?)),
        Some(_) => Err(msg("clear must be \"gear\" or a list of item names")),
    }
}

fn parse_ammo(v: Option<&Json>) -> Res<Vec<(String, i32)>> {
    match v {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(Json::Obj(m)) => {
            let mut out: Vec<(String, i32)> = Vec::with_capacity(m.len());
            for (k, val) in m {
                let Some(c) = val.as_i64() else {
                    return Err(msg(format!("ammo count for {k} must be an integer")));
                };
                let Ok(n) = i32::try_from(c) else {
                    return Err(msg(format!("ammo {k}={c} is out of range")));
                };
                out.push((k.clone(), n));
            }
            Ok(out)
        }
        Some(_) => Err(msg("ammo must be an object mapping item names to counts")),
    }
}

fn sync_expansions(touched: &HS<String>, own: &HM<String, bool>, s: &mut Save) -> Res<()> {
    for (kind, ammo, bag, caps) in EXPANSIONS {
        let tiers: [String; 3] = BAGS.map(|t| format!("{bag}{t}"));
        let hit: bool = ammo.is_some_and(|a| touched.contains(a)) || tiers.iter().any(|t| touched.contains(t));
        if !hit {
            continue;
        }
        let idx: Option<usize> = tiers.iter().rposition(|t| own.get(t).copied().unwrap_or(false));
        let cap: i32 = idx.map(|i| caps[i]).unwrap_or(0);
        let actor: String = idx.map(|i| tiers[i].clone()).unwrap_or_default();
        let max_name: String = format!("PouchContentMaxNum.{kind}");
        let exp_name: String = format!("CurrentExpansionActor_{kind}");
        set_opt(s, hash_name(&max_name), &max_name, Val::Int(cap))?;
        set_opt(s, hash_name(&exp_name), &exp_name, Val::Str(actor))?;
    }
    Ok(())
}

fn highest<'a, T: Copy>(table: &[(&str, T)], default: T, own: &HM<String, bool>) -> T {
    for (item, val) in table.iter().rev() {
        if own.get(*item).copied().unwrap_or(false) {
            return *val;
        }
    }
    default
}

fn sync_player_gear(
    touched: &HS<String>,
    own: &HM<String, bool>,
    has_ocarina_flag: bool,
    s: &mut Save,
) -> Res<()> {
    if STRENGTH.iter().any(|(a, _)| touched.contains(*a)) {
        let grade: &str = highest(&STRENGTH, "None", own);
        set_opt(s, hash_name("PlayerStatus.LiftGrade"), "PlayerStatus.LiftGrade", Val::Enum(hash_name(grade)))?;
        let eh: u32 = hash_name("PlayerStatus.EquipHandArmor");
        if s.row(eh).is_some() {
            let cur: String = row_str(s, eh);
            if grade == "None" {
                set_opt(s, eh, "PlayerStatus.EquipHandArmor", Val::Str(String::new()))?;
            } else if !cur.is_empty() && !own.get(&cur).copied().unwrap_or(false) {
                let top: String = STRENGTH.iter().rev().find(|(a, _)| own.get(*a).copied().unwrap_or(false)).map(|(a, _)| (*a).to_string()).unwrap_or_default();
                set_opt(s, eh, "PlayerStatus.EquipHandArmor", Val::Str(top))?;
            }
        }
    }
    if SCALES.iter().any(|(a, _)| touched.contains(*a)) {
        let depth: f32 = highest(&SCALES, 3.0, own);
        set_opt(s, hash_name("PlayerStatus.DiveDepth"), "PlayerStatus.DiveDepth", Val::Float(depth))?;
    }
    if OCARINAS.iter().any(|a| touched.contains(*a)) {
        let mut oc: &str = "";
        for a in OCARINAS.iter().rev() {
            if own.get(*a).copied().unwrap_or(false) {
                oc = a;
                break;
            }
        }
        set_opt(s, hash_name("PlayerStatus.EquipOcarina"), "PlayerStatus.EquipOcarina", Val::Str(oc.to_string()))?;
        if !has_ocarina_flag {
            set_opt(s, hash_name("HavePreparedToPlayOcarina"), "HavePreparedToPlayOcarina", Val::Bool(!oc.is_empty()))?;
        }
    }
    if touched.contains("Item_Bottle") {
        if !own.get("Item_Bottle").copied().unwrap_or(false) {
            for b in BOTTLES {
                let iv: String = format!("PlayerStatus.AssignableItem.BottleInfo.{b}.IsValid");
                let bi: String = format!("PlayerStatus.AssignableItem.BottleInfo.{b}.BottleItem");
                let sn: String = format!("PouchData.{b}.StockNum");
                set_opt(s, hash_name(&iv), &iv, Val::Bool(false))?;
                set_opt(s, hash_name(&bi), &bi, Val::Enum(hash_name("Empty")))?;
                set_opt(s, hash_name(&sn), &sn, Val::Int(0))?;
            }
        } else {
            let any_valid: bool = BOTTLES[..4].iter().any(|b| {
                let iv: String = format!("PlayerStatus.AssignableItem.BottleInfo.{b}.IsValid");
                matches!(s.get(hash_name(&iv)), Some(Val::Bool(true)))
            });
            if !any_valid {
                set_opt(s, hash_name("PouchData.BottleA.StockNum"), "PouchData.BottleA.StockNum", Val::Int(1))?;
                set_opt(s, hash_name("PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid"), "PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid", Val::Bool(true))?;
                set_opt(s, hash_name("PlayerStatus.AssignableItem.BottleInfo.BottleA.BottleItem"), "PlayerStatus.AssignableItem.BottleInfo.BottleA.BottleItem", Val::Enum(hash_name("Empty")))?;
            }
        }
    }
    Ok(())
}

fn apply_items_and_ammo(
    rec: &Json,
    s: &mut Save,
    have: &HS<String>,
    own: &mut HM<String, bool>,
    has_ocarina_flag: bool,
) -> Res<()> {
    let (clear_is_gear, raw_clear): (bool, Vec<String>) = parse_clear(rec.get("clear"))?;
    let items: Vec<String> = parse_str_list(rec.get("items"), "items")?;
    let ammo: Vec<(String, i32)> = parse_ammo(rec.get("ammo"))?;
    for n in raw_clear.iter().chain(items.iter()).chain(ammo.iter().map(|x| &x.0)) {
        if !have.contains(n.as_str()) {
            return Err(msg(format!(
                "unknown item '{n}' (no IsGet.{n} in the game's names)"
            )));
        }
    }
    let check_own: Box<dyn Iterator<Item = &String>> = if clear_is_gear {
        Box::new(items.iter())
    } else {
        Box::new(items.iter().chain(raw_clear.iter()))
    };
    for n in check_own {
        if !own.contains_key(n.as_str()) {
            return Err(msg(format!(
                "the base save has no row for {n}: pick another base"
            )));
        }
    }
    let items_set: HS<String> = items.iter().cloned().collect();
    let clear: Vec<String> = raw_clear
        .into_iter()
        .filter(|n| own.contains_key(n.as_str()) && !items_set.contains(n.as_str()))
        .collect();
    for n in &clear {
        own.insert(n.clone(), false);
    }
    for n in &items {
        own.insert(n.clone(), true);
    }
    let mut ammo_map: HM<String, i32> = HM::with_capacity(ammo.len());
    for (n, c) in &ammo {
        let Some(top) = cap_for(n, own) else {
            return Err(msg(format!(
                "{n} is not an ammo item (known: {})",
                ammo_names()
            )));
        };
        if !own.get(n.as_str()).copied().unwrap_or(false) {
            return Err(msg(format!("ammo for {n} but it is not in items: add it")));
        }
        if top == 0 {
            let bag: &str = bag_prefix_of(n);
            return Err(msg(format!(
                "ammo for {n} without its bag: add {bag}Small to items"
            )));
        }
        if *c < 0 || *c > top {
            return Err(msg(format!(
                "ammo {n}={c} is above what the owned bag holds ({top})"
            )));
        }
        ammo_map.insert(n.clone(), *c);
    }
    let mut seen: HS<String> = HS::new();
    let mut ordered: Vec<String> = Vec::new();
    for n in clear.iter().chain(items.iter()) {
        if seen.insert(n.clone()) {
            ordered.push(n.clone());
        }
    }
    for n in &ordered {
        let on: bool = items_set.contains(n.as_str());
        let get_name: String = format!("IsGet.{n}");
        set_req(s, hash_name(&get_name), &get_name, Val::Bool(on))?;
        let stock_name: String = format!("PouchData.{n}.StockNum");
        let stock: i32 = if on { ammo_map.get(n.as_str()).copied().unwrap_or(1) } else { 0 };
        set_opt(s, hash_name(&stock_name), &stock_name, Val::Int(stock))?;
    }
    for (n, c) in &ammo {
        if !seen.contains(n.as_str()) {
            let stock_name: String = format!("PouchData.{n}.StockNum");
            set_opt(s, hash_name(&stock_name), &stock_name, Val::Int(*c))?;
        }
    }
    sync_expansions(&seen, own, s)?;
    sync_player_gear(&seen, own, has_ocarina_flag, s)
}

fn slot_item(s: &str) -> Option<String> {
    match s {
        "Empty" => None,
        "SlingShot" => Some("Weapon_Range_SlingShot".to_string()),
        "Bow" => Some("Weapon_Range_Bow".to_string()),
        _ => Some(format!("Item_{s}")),
    }
}

fn apply_worn(
    rec: &Json,
    age: &str,
    s: &mut Save,
    have: &HS<String>,
    own: &HM<String, bool>,
    by_name: &HM<String, &Flag>,
) -> Res<()> {
    let worn: &[(String, Json)] = match rec.get("worn") {
        None | Some(Json::Null) => &[],
        Some(Json::Obj(m)) => m.as_slice(),
        Some(_) => return Err(msg("worn must be an object")),
    };
    for (k, _) in worn {
        if !matches!(k.as_str(), "weapon" | "shield" | "slot") {
            return Err(msg(format!("worn.{k}: only weapon, shield, slot")));
        }
    }
    for (key, row) in [
        ("weapon", "PlayerStatus.EquipWeapon"),
        ("shield", "PlayerStatus.EquipShield"),
    ] {
        let entry: Option<&Json> = worn.iter().find(|x| x.0 == key).map(|x| &x.1);
        let h: u32 = hash_name(row);
        let w: String = match entry {
            Some(Json::Str(x)) => x.clone(),
            Some(Json::Null) => String::new(),
            Some(_) => return Err(msg(format!("worn.{key} must be a string or null"))),
            None => row_str(s, h),
        };
        if entry.is_some() {
            if !w.is_empty() && !have.contains(w.as_str()) {
                return Err(msg(format!("unknown item '{w}' in worn.{key}")));
            }
            set_req(s, h, row, Val::Str(w.clone()))?;
        }
        if !w.is_empty() && have.contains(w.as_str()) && !own.get(w.as_str()).copied().unwrap_or(false) {
            let tail: &str = if entry.is_some() {
                ""
            } else {
                " (the base wears it, the recipe takes it away)"
            };
            return Err(msg(format!(
                "{w} is worn but not owned{tail}: add it to items, or set worn.{key} to null"
            )));
        }
    }
    if let Some((_, slot_val)) = worn.iter().find(|x| x.0 == "slot")
        && *slot_val != Json::Null
    {
        let Some(slot) = slot_val.as_str() else {
            return Err(msg("worn.slot must be a string or null"));
        };
        if let Some(it) = slot_item(slot) {
            if !have.contains(it.as_str()) {
                return Err(msg(format!("unknown slot item '{slot}'")));
            }
            if !own.get(it.as_str()).copied().unwrap_or(false) {
                return Err(msg(format!(
                    "slot item {slot} is worn but not owned: add {it} to items"
                )));
            }
        }
        if CHILD_ONLY.contains(&slot) && age == "adult" {
            return Err(msg(format!("slot item {slot} is child only")));
        }
        let row: &str = if age == "child" {
            "PlayerStatus.AssignableItem.Child"
        } else {
            "PlayerStatus.AssignableItem.Adult"
        };
        if let Some(f) = by_name.get(row)
            && let Body::Values(vals) = &f.body
            && !vals.is_empty()
            && !vals.iter().any(|x| x == slot)
        {
            return Err(msg(format!("unknown slot item '{slot}'")));
        }
        set_req(s, hash_name(row), row, Val::Enum(hash_name(slot)))?;
    }
    Ok(())
}

fn apply_numbers(rec: &Json, s: &mut Save) -> Res<()> {
    let max_life_h: u32 = hash_name("PlayerStatus.MaxLife");
    let life_h: u32 = hash_name("PlayerStatus.Life");
    let mx: i32 = match rec.get("max_hearts") {
        None => row_int(s, max_life_h, "PlayerStatus.MaxLife")?,
        Some(v) => {
            let Some(n) = as_num(v) else {
                return Err(msg("max_hearts must be a finite number"));
            };
            if n < 0.0 || n > 1000.0 {
                return Err(msg("max_hearts is out of range"));
            }
            (n * 4.0).round() as i32
        }
    };
    let life: i32 = match rec.get("hearts") {
        None => mx,
        Some(v) => {
            let Some(n) = as_num(v) else {
                return Err(msg("hearts must be a finite number"));
            };
            if n < -1000.0 || n > 1000.0 {
                return Err(msg("hearts is out of range"));
            }
            (n * 4.0).round() as i32
        }
    };
    if life < 0 || life > mx {
        return Err(msg(format!(
            "hearts is out of range (0 to {})",
            mx as f64 / 4.0
        )));
    }
    set_req(s, max_life_h, "PlayerStatus.MaxLife", Val::Int(mx))?;
    set_req(s, life_h, "PlayerStatus.Life", Val::Int(life))?;
    let mp_max_h: u32 = hash_name("PlayerStatus.MPMax");
    let mp_h: u32 = hash_name("PlayerStatus.MP");
    let mp: i32 = match rec.get("max_magic") {
        None => row_int(s, mp_max_h, "PlayerStatus.MPMax")?,
        Some(v) => {
            let Some(n) = v.as_i64() else {
                return Err(msg("max_magic must be an integer"));
            };
            let Ok(m) = i32::try_from(n) else {
                return Err(msg("max_magic is out of range"));
            };
            if m < 0 {
                return Err(msg("max_magic must be 0 or more"));
            }
            m
        }
    };
    if let Some(v) = rec.get("magic") {
        let Some(n) = v.as_i64() else {
            return Err(msg("magic must be an integer"));
        };
        if n < 0 || n > mp as i64 {
            return Err(msg(format!("magic {n} is above max_magic ({mp})")));
        }
        if rec.get("max_magic").is_some() {
            set_req(s, mp_max_h, "PlayerStatus.MPMax", Val::Int(mp))?;
        }
        set_req(s, mp_h, "PlayerStatus.MP", Val::Int(n as i32))?;
    } else if rec.get("max_magic").is_some() {
        set_req(s, mp_max_h, "PlayerStatus.MPMax", Val::Int(mp))?;
    }
    if let Some(v) = rec.get("rupees") {
        let Some(r) = v.as_i64() else {
            return Err(msg("rupees must be 0 to 999"));
        };
        if !(0..=999).contains(&r) {
            return Err(msg("rupees must be 0 to 999"));
        }
        set_req(s, hash_name("PlayerStatus.CurrentRupee"), "PlayerStatus.CurrentRupee", Val::Int(r as i32))?;
    }
    Ok(())
}

fn apply_flags(rec: &Json, s: &mut Save, by_name: &HM<String, &Flag>) -> Res<()> {
    let entries: &[(String, Json)] = match rec.get("flags") {
        None | Some(Json::Null) => return Ok(()),
        Some(Json::Obj(m)) => m.as_slice(),
        Some(_) => return Err(msg("flags must be an object")),
    };
    for (n, v) in entries {
        if n.starts_with("Player_Pos") {
            return Err(msg(format!("unknown flag '{n}' (the game's own flag name)")));
        }
        if MANAGED.iter().any(|p| n.starts_with(p)) {
            return Err(msg(format!(
                "{n} is an item or player row: use items, ammo, worn, hearts, magic or rupees"
            )));
        }
        let Some(f) = by_name.get(n.as_str()) else {
            return Err(msg(format!("unknown flag '{n}' (the game's own flag name)")));
        };
        if !matches!(f.ty.as_str(), "Bool" | "BoolExp" | "Int") {
            return Err(msg(format!(
                "flag {n} is a {}: only Bool and Int flags are written",
                f.ty
            )));
        }
        let h: u32 = f.hash as u32;
        if s.row(h).is_none() {
            return Err(msg(format!(
                "the base save has no row for flag {n} (new rows cannot be added): pick a base that has it"
            )));
        }
        let val: Val = if f.ty == "Int" {
            let Some(i) = v.as_i64() else {
                return Err(msg(format!("flag {n} expects an integer")));
            };
            let Ok(x) = i32::try_from(i) else {
                return Err(msg(format!("flag {n} integer out of range")));
            };
            Val::Int(x)
        } else {
            let b: bool = match v {
                Json::Bool(b) => *b,
                Json::Int(0) => false,
                Json::Int(1) => true,
                _ => return Err(msg(format!("flag {n} is on or off"))),
            };
            Val::Bool(b)
        };
        set_req(s, h, n, val)?;
    }
    Ok(())
}

fn apply_steps(rec: &Json, s: &mut Save, by_name: &HM<String, &Flag>) -> Res<()> {
    let entries: &[(String, Json)] = match rec.get("steps") {
        None | Some(Json::Null) => return Ok(()),
        Some(Json::Obj(m)) => m.as_slice(),
        Some(_) => return Err(msg("steps must be an object")),
    };
    for (n, v) in entries {
        let Some(val_name) = v.as_str() else {
            return Err(msg(format!("step {n} expects a string value")));
        };
        let Some(f) = by_name.get(n.as_str()).filter(|f| f.ty == "Enum") else {
            return Err(msg(format!(
                "unknown story row '{n}' (steps takes an Enum row of the game, e.g. Step_SageOfWater)"
            )));
        };
        let h: u32 = f.hash as u32;
        if s.row(h).is_none() {
            return Err(msg(format!(
                "the base save has no row for {n} (new rows cannot be added): pick a base that has it"
            )));
        }
        let Body::Values(vals) = &f.body else {
            return Err(msg(format!(
                "the list of values for {n} is not known: steps cannot check '{val_name}'"
            )));
        };
        if vals.is_empty() {
            return Err(msg(format!(
                "the list of values for {n} is not known: steps cannot check '{val_name}'"
            )));
        }
        if !vals.iter().any(|x| x == val_name) {
            return Err(msg(format!(
                "'{val_name}' is not a value of {n} (valid: {})",
                vals.join(", ")
            )));
        }
        set_req(s, h, n, Val::Enum(hash_name(val_name)))?;
    }
    Ok(())
}

pub fn apply(rec: &Json, s: &mut Save, l: &FlagList) -> Res<(String, String, usize)> {
    let Some(obj) = rec.as_obj() else {
        return Err(msg("recipe must be a JSON object"));
    };
    validate_top_keys(obj)?;
    let (age, map, pos, yaw): (String, String, [f32; 3], Option<f64>) = validate_place(rec)?;
    let mut by_name: HM<String, &Flag> = HM::new();
    let mut have: HS<String> = HS::new();
    let mut own: HM<String, bool> = HM::new();
    for f in &l.flags {
        if f.ty == KEYED {
            continue;
        }
        if let Some(n) = &f.name {
            by_name.insert(n.clone(), f);
            if let Some(item) = n.strip_prefix("IsGet.") {
                have.insert(item.to_string());
                if let Some(Val::Bool(b)) = s.get(f.hash as u32) {
                    own.insert(item.to_string(), b);
                }
            }
        }
    }
    set_req(s, hash_name(BANC), BANC, Val::Str(map.clone()))?;
    if map.len() < 32 {
        set_opt(s, BANC_SHORT, "0x4a6bdb7d", Val::Str(map.clone()))?;
    }
    set_req(s, hash_name(CHILD), CHILD, Val::Bool(age == "child"))?;
    for row in POS_ROWS {
        set_req(s, hash_name(row), row, Val::Vec3(pos))?;
    }
    set_req(s, POS_SHORT, "0x8773f02d", Val::Vec3(pos))?;
    if let Some(deg) = yaw {
        let rad: f32 = deg.to_radians() as f32;
        set_req(s, hash_name(RAD_Y), RAD_Y, Val::Float(rad))?;
        set_opt(s, hash_name(MAP_ROT), MAP_ROT, Val::Float((deg - 180.0) as f32))?;
    }
    let has_ocarina_flag: bool = rec
        .get("flags")
        .and_then(Json::as_obj)
        .is_some_and(|m| m.iter().any(|(k, _)| k == "HavePreparedToPlayOcarina"));
    apply_items_and_ammo(rec, s, &have, &mut own, has_ocarina_flag)?;
    apply_worn(rec, &age, s, &have, &own, &by_name)?;
    apply_numbers(rec, s)?;
    apply_flags(rec, s, &by_name)?;
    apply_steps(rec, s, &by_name)?;
    let drop_keys: BS<u64> = forget_keys_set(rec.get("forget_keys"), s, l)?;
    let mut forgot: usize = 0;
    for k in drop_keys {
        if s.set_key(k, false) {
            forgot += 1;
        }
    }
    Ok((map, age, forgot))
}

fn clean_path_in(p: &P, cwd: &P) -> PB {
    let abs: PB = if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    let mut out: PB = PB::new();
    for c in abs.components() {
        match c {
            C::CurDir => {}
            C::ParentDir => {
                out.pop();
            }
            _ => out.push(c.as_os_str()),
        }
    }
    out
}

fn resolved_path_in(p: &P, cwd: &P) -> Res<PB> {
    let abs: PB = if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    if abs.exists() {
        return Ok(fs::canonicalize(&abs)?);
    }
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name()) {
        let dir: PB = if parent.as_os_str().is_empty() {
            cwd.to_path_buf()
        } else {
            parent.to_path_buf()
        };
        if dir.exists() {
            return Ok(fs::canonicalize(dir)?.join(name));
        }
    }
    Ok(clean_path_in(&abs, cwd))
}

fn same_path(a: &P, b: &P) -> Res<bool> {
    if a == b {
        return Ok(true);
    }
    let cwd: PB = std::env::current_dir()?;
    let ra: PB = resolved_path_in(a, &cwd)?;
    let rb: PB = resolved_path_in(b, &cwd)?;
    let sa: String = ra.to_string_lossy().replace('\\', "/");
    let sb: String = rb.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        Ok(sa.eq_ignore_ascii_case(&sb))
    } else {
        Ok(sa == sb)
    }
}

fn guard_paths_in(base: &P, out: &P, cwd: &P) -> Res<()> {
    if !base.is_file() {
        return Err(msg(format!("base save not found: {}", base.display())));
    }
    let abs_out: PB = if out.is_absolute() {
        out.to_path_buf()
    } else {
        cwd.join(out)
    };
    if abs_out.is_dir() {
        return Err(msg(format!("output path is a directory: {}", out.display())));
    }
    if same_path(base, &abs_out)? {
        return Err(Error::Format(
            "save-build: refusing to overwrite --base in place",
        ));
    }
    let res_out: PB = resolved_path_in(out, cwd)?;
    let low: String = res_out.to_string_lossy().replace('\\', "/").to_lowercase();
    if low.contains("/nand/")
        || (low.contains("/eden/") && low.contains("/save/"))
        || low.contains("/bis/user/save/")
    {
        return Err(Error::Format(
            "save-build: refusing to write into an emulator save folder",
        ));
    }
    Ok(())
}

fn guard_paths(base: &P, out: &P) -> Res<()> {
    let cwd: PB = std::env::current_dir()?;
    guard_paths_in(base, out, &cwd)
}

pub fn build(recipe: &P, base: &P, out: &P) -> Res<Built> {
    guard_paths(base, out)?;
    let l: &FlagList = flag_list()?;
    let text: String = fs::read_to_string(recipe)
        .map_err(|e| msg(format!("cannot read recipe {}: {e}", recipe.display())))?;
    let rec: Json = json::parse(&text)?;
    let raw: Vec<u8> = fs::read(base)?;
    let mut s: Save = parse(&raw, l)?;
    let (map, age, forgot_keys): (String, String, usize) = apply(&rec, &mut s, l)?;
    let bytes: Vec<u8> = write(&s);
    let back: Save = parse(&bytes, l)?;
    if back != s || write(&back) != bytes {
        return Err(Error::Format(
            "save-build: written save did not round-trip identically",
        ));
    }
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let seq: u64 = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name: String = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "progress.sav".to_string());
    let dir: &P = out
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| P::new("."));
    let tmp: PB = dir.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, &bytes)?;
    if let Err(e) = fs::rename(&tmp, out) {
        let _ = fs::remove_file(&tmp);
        return Err(Error::Io(e));
    }
    Ok(Built {
        out: out.to_string_lossy().into_owned(),
        map,
        age,
        forgot_keys,
        bytes: bytes.len(),
    })
}

pub fn cli(o: &Opts) -> Ask<Said> {
    let (Some(rp), Some(bp), Some(op)): (Option<&P>, Option<&P>, Option<&P>) = (
        o.recipe.as_deref(),
        o.base.as_deref(),
        o.out.as_deref(),
    ) else {
        return Err(No::from(Error::Format(
            "usage: save-build --recipe <file.json> --base <progress.sav> --out <progress.sav>",
        )));
    };
    let r: Built = build(rp, bp, op)?;
    let j: Json = Json::obj()
        .with("out", r.out.as_str().into())
        .with("map", r.map.as_str().into())
        .with("age", r.age.as_str().into())
        .with("forgot_keys", Json::Int(r.forgot_keys as i64))
        .with("bytes", Json::Int(r.bytes as i64));
    said(j, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::save::model::{HEAD, MAGIC, SENTINEL};
    use std::process::ExitCode;

    fn le(x: u32) -> Vec<u8> {
        x.to_le_bytes().to_vec()
    }

    fn text_seg(s: &str, n: usize) -> Vec<u8> {
        let mut b: Vec<u8> = vec![0; n];
        b[..s.len()].copy_from_slice(s.as_bytes());
        b
    }

    fn vec3_seg(v: [f32; 3]) -> Vec<u8> {
        let mut b: Vec<u8> = Vec::new();
        for x in v {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b
    }

    fn base_save_with(keys: &[u64]) -> Vec<u8> {
        let mut cells: Vec<(u32, Option<Vec<u8>>, u32)> = vec![
            (hash_name(BANC), Some(text_seg("KokiriForest_Child", 64)), 0),
            (BANC_SHORT, Some(text_seg("KokiriForest_Child", 32)), 0),
            (hash_name(CHILD), None, 1),
            (hash_name("PlayerStatus.SavePos"), Some(vec3_seg([0.0, 0.0, 0.0])), 0),
            (hash_name("Player_Pos_For_Map"), Some(vec3_seg([0.0, 0.0, 0.0])), 0),
            (POS_SHORT, Some(vec3_seg([0.0, 0.0, 0.0])), 0),
            (hash_name(RAD_Y), None, 0.0f32.to_bits()),
            (hash_name(MAP_ROT), None, (-180.0f32).to_bits()),
            (hash_name("PlayerStatus.MaxLife"), None, 12u32),
            (hash_name("PlayerStatus.Life"), None, 12u32),
            (hash_name("PlayerStatus.MPMax"), None, 0u32),
            (hash_name("PlayerStatus.MP"), None, 0u32),
            (hash_name("PlayerStatus.CurrentRupee"), None, 0u32),
            (hash_name("PlayerStatus.EquipWeapon"), Some(text_seg("", 64)), 0),
            (hash_name("PlayerStatus.EquipShield"), Some(text_seg("", 64)), 0),
            (hash_name("PlayerStatus.EquipHandArmor"), Some(text_seg("", 64)), 0),
            (hash_name("PlayerStatus.LiftGrade"), None, hash_name("None")),
            (hash_name("PlayerStatus.DiveDepth"), None, 3.0f32.to_bits()),
            (hash_name("PlayerStatus.EquipOcarina"), Some(text_seg("", 64)), 0),
            (hash_name("HavePreparedToPlayOcarina"), None, 0u32),
            (hash_name("PlayerStatus.AssignableItem.Child"), None, hash_name("Empty")),
            (hash_name("PlayerStatus.AssignableItem.Adult"), None, hash_name("Empty")),
            (hash_name("Step_SageOfWater"), None, hash_name("Ready")),
            (hash_name("Step_SubEvent_AllBossBattle"), None, hash_name("Ready")),
            (hash_name("Morpha_DeleteWater"), None, 0u32),
            (hash_name("DefeatedEnemyNum.Enemy_DungeonBoss_Morpha"), None, 0u32),
            (hash_name("GoronCity_LostWood_WallCrack_Broke"), None, 1u32),
            (hash_name("IsGet.Item_Bottle"), None, 0u32),
            (hash_name("IsGet.Item_Hookshot"), None, 0u32),
            (hash_name("IsGet.Item_Ocarina_Fairy"), None, 0u32),
            (hash_name("IsGet.Item_Ocarina_Time"), None, 0u32),
            (hash_name("IsGet.Item_Scale_Silver"), None, 0u32),
            (hash_name("IsGet.Item_Scale_Gold"), None, 0u32),
            (hash_name("IsGet.Armor_Child_Gauntlet_Goron"), None, 0u32),
            (hash_name("IsGet.Armor_Adult_Gauntlet_Silver"), None, 0u32),
            (hash_name("IsGet.Armor_Adult_Gauntlet_Gold"), None, 0u32),
            (hash_name("IsGet.Item_Wallet_Small"), None, 1u32),
            (hash_name("IsGet.Item_Wallet_Medium"), None, 0u32),
            (hash_name("IsGet.Item_Wallet_Large"), None, 0u32),
            (hash_name("IsGet.Item_Bombchu"), None, 0u32),
            (hash_name("PouchData.Item_Bombchu.StockNum"), None, 0u32),
            (hash_name("IsGet.Weapon_Range_Bow"), None, 0u32),
            (hash_name("IsGet.Weapon_Range_SlingShot"), None, 0u32),
            (hash_name("IsGet.Weapon_Shield_Deku"), None, 0u32),
            (hash_name("IsGet.Weapon_Shield_Hylian"), None, 0u32),
            (hash_name("IsGet.Weapon_Sword_Kokiri"), None, 0u32),
            (hash_name("IsGet.Weapon_Sword_Master"), None, 0u32),
            (hash_name("IsGet.Item_DinFire"), None, 0u32),
        ];
        for (kind, ammo, bag, _) in EXPANSIONS {
            let max_n: String = format!("PouchContentMaxNum.{kind}");
            let exp_n: String = format!("CurrentExpansionActor_{kind}");
            cells.push((hash_name(&max_n), None, 0u32));
            cells.push((hash_name(&exp_n), Some(text_seg("", 64)), 0));
            if let Some(a) = ammo {
                cells.push((hash_name(&format!("IsGet.{a}")), None, 0u32));
                cells.push((hash_name(&format!("PouchData.{a}.StockNum")), None, 0u32));
            }
            if bag != "Item_Wallet_" {
                for tier in BAGS {
                    let b_name: String = format!("{bag}{tier}");
                    cells.push((hash_name(&format!("IsGet.{b_name}")), None, 0u32));
                    cells.push((hash_name(&format!("PouchData.{b_name}.StockNum")), None, 0u32));
                }
            }
        }
        for b in BOTTLES {
            cells.push((hash_name(&format!("PlayerStatus.AssignableItem.BottleInfo.{b}.IsValid")), None, 0u32));
            cells.push((hash_name(&format!("PlayerStatus.AssignableItem.BottleInfo.{b}.BottleItem")), None, hash_name("Empty")));
            cells.push((hash_name(&format!("PouchData.{b}.StockNum")), None, 0u32));
        }
        let start: usize = HEAD + 8 * cells.len() + 8;
        let mut b: Vec<u8> = vec![0; HEAD];
        b[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        b[4..8].copy_from_slice(&le(0x2d80eb));
        b[8..12].copy_from_slice(&le(start as u32));
        let mut pos: usize = start;
        let mut segs: Vec<u8> = Vec::new();
        for (h, seg, val) in cells {
            b.extend_from_slice(&h.to_le_bytes());
            match seg {
                Some(s) => {
                    b.extend_from_slice(&le(pos as u32));
                    pos += s.len();
                    segs.extend_from_slice(&s);
                }
                None => b.extend_from_slice(&val.to_le_bytes()),
            }
        }
        b.extend_from_slice(&SENTINEL.to_le_bytes());
        b.extend_from_slice(&le(pos as u32));
        b.extend_from_slice(&segs);
        let mut sorted: Vec<u64> = keys.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        for k in sorted {
            b.extend_from_slice(&k.to_le_bytes());
        }
        b.extend_from_slice(&0u64.to_le_bytes());
        b
    }

    fn run_apply(rec_str: &str, keys: &[u64]) -> Res<(Save, String, String, usize)> {
        let l: &FlagList = flag_list().unwrap();
        let raw: Vec<u8> = base_save_with(keys);
        let mut s: Save = parse(&raw, l).unwrap();
        let rec: Json = json::parse(rec_str).unwrap();
        let (m, a, f): (String, String, usize) = apply(&rec, &mut s, l)?;
        let rt: Save = parse(&write(&s), l).unwrap();
        Ok((rt, m, a, f))
    }

    struct TempDir(PB);

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n: u64 = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let d: PB = std::env::temp_dir().join(format!("ootrr-save-build-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn applies_map_age_pos_and_yaw() {
        let (rt, map, age, forgot): (Save, String, String, usize) = run_apply(
            r#"{"recipe_version":1,"age":"adult","map":"WaterTemple","pos":[1.5,2.5,-3.5],"yaw":90,"measured":"by hand"}"#,
            &[],
        )
        .unwrap();
        assert_eq!((map.as_str(), age.as_str(), forgot), ("WaterTemple", "adult", 0));
        assert_eq!(rt.get(hash_name(BANC)), Some(Val::Str("WaterTemple".into())));
        assert_eq!(rt.get(BANC_SHORT), Some(Val::Str("WaterTemple".into())));
        assert_eq!(rt.get(hash_name(CHILD)), Some(Val::Bool(false)));
        assert_eq!(rt.get(hash_name("PlayerStatus.SavePos")), Some(Val::Vec3([1.5, 2.5, -3.5])));
        assert_eq!(rt.get(hash_name("Player_Pos_For_Map")), Some(Val::Vec3([1.5, 2.5, -3.5])));
        assert_eq!(rt.get(POS_SHORT), Some(Val::Vec3([1.5, 2.5, -3.5])));
        let Some(Val::Float(ry)) = rt.get(hash_name(RAD_Y)) else {
            panic!("missing SavePosRadY");
        };
        assert!((ry - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        let Some(Val::Float(mr)) = rt.get(hash_name(MAP_ROT)) else {
            panic!("missing Player_Rot_For_Map");
        };
        assert!((mr - (-90.0)).abs() < 1e-4);

        let (long_rt, _, _, _): (Save, String, String, usize) = run_apply(
            r#"{"age":"adult","map":"KakarikoVillage_Adult_Alternative","pos":[0,0,0]}"#,
            &[],
        )
        .unwrap();
        assert_eq!(long_rt.get(hash_name(BANC)), Some(Val::Str("KakarikoVillage_Adult_Alternative".into())));
        assert_eq!(long_rt.get(BANC_SHORT), Some(Val::Str("KokiriForest_Child".into())));
    }

    #[test]
    fn full_recipe_round_trip_with_items_expansions_gear_worn_numbers_flags_steps() {
        let rec: &str = r#"{
            "recipe_version": 1,
            "name": "full-test",
            "note": "integration test",
            "base": "clean-child",
            "age": "child",
            "map": "WaterTemple",
            "pos": [-4.5, 132.5, -91.8],
            "yaw": -85,
            "measured": "in test",
            "hearts": 7.5,
            "max_hearts": 8,
            "magic": 16,
            "max_magic": 240,
            "rupees": 321,
            "clear": "gear",
            "items": [
                "Weapon_Sword_Kokiri",
                "Weapon_Shield_Deku",
                "Item_Bomb",
                "Item_BombBag_Medium",
                "Item_Bombchu",
                "Item_Ocarina_Fairy",
                "Item_Scale_Silver",
                "Armor_Child_Gauntlet_Goron",
                "Item_Wallet_Medium",
                "Item_Bottle"
            ],
            "ammo": {"Item_Bomb": 25, "Item_Bombchu": 40},
            "worn": {"weapon": "Weapon_Sword_Kokiri", "shield": "Weapon_Shield_Deku", "slot": "Bomb"},
            "flags": {"Morpha_DeleteWater": true, "GoronCity_LostWood_WallCrack_Broke": 0, "DefeatedEnemyNum.Enemy_DungeonBoss_Morpha": 1},
            "steps": {"Step_SageOfWater": "Step07_2", "Step_SubEvent_AllBossBattle": "Finish"}
        }"#;
        let (rt, map, age, _): (Save, String, String, usize) = run_apply(rec, &[]).unwrap();
        assert_eq!((map.as_str(), age.as_str()), ("WaterTemple", "child"));
        assert_eq!(rt.get(hash_name(CHILD)), Some(Val::Bool(true)));
        assert_eq!(rt.get(hash_name("PlayerStatus.MaxLife")), Some(Val::Int(32)));
        assert_eq!(rt.get(hash_name("PlayerStatus.Life")), Some(Val::Int(30)));
        assert_eq!(rt.get(hash_name("PlayerStatus.MPMax")), Some(Val::Int(240)));
        assert_eq!(rt.get(hash_name("PlayerStatus.MP")), Some(Val::Int(16)));
        assert_eq!(rt.get(hash_name("PlayerStatus.CurrentRupee")), Some(Val::Int(321)));
        assert_eq!(rt.get(hash_name("IsGet.Item_Bomb")), Some(Val::Bool(true)));
        assert_eq!(rt.get(hash_name("PouchData.Item_Bomb.StockNum")), Some(Val::Int(25)));
        assert_eq!(rt.get(hash_name("PouchData.Item_Bombchu.StockNum")), Some(Val::Int(40)));
        assert_eq!(rt.get(hash_name("PouchContentMaxNum.Bomb")), Some(Val::Int(30)));
        assert_eq!(rt.get(hash_name("CurrentExpansionActor_Bomb")), Some(Val::Str("Item_BombBag_Medium".into())));
        assert_eq!(rt.get(hash_name("PouchContentMaxNum.Rupee")), Some(Val::Int(500)));
        assert_eq!(rt.get(hash_name("CurrentExpansionActor_Rupee")), Some(Val::Str("Item_Wallet_Medium".into())));
        assert_eq!(rt.get(hash_name("PlayerStatus.LiftGrade")), Some(Val::Enum(hash_name("Low"))));
        assert_eq!(rt.get(hash_name("PlayerStatus.DiveDepth")), Some(Val::Float(6.0)));
        assert_eq!(rt.get(hash_name("PlayerStatus.EquipOcarina")), Some(Val::Str("Item_Ocarina_Fairy".into())));
        assert_eq!(rt.get(hash_name("HavePreparedToPlayOcarina")), Some(Val::Bool(true)));
        assert_eq!(rt.get(hash_name("PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid")), Some(Val::Bool(true)));
        assert_eq!(rt.get(hash_name("PlayerStatus.AssignableItem.BottleInfo.BottleA.BottleItem")), Some(Val::Enum(hash_name("Empty"))));
        assert_eq!(rt.get(hash_name("PouchData.BottleA.StockNum")), Some(Val::Int(1)));
        assert_eq!(rt.get(hash_name("PlayerStatus.EquipWeapon")), Some(Val::Str("Weapon_Sword_Kokiri".into())));
        assert_eq!(rt.get(hash_name("PlayerStatus.EquipShield")), Some(Val::Str("Weapon_Shield_Deku".into())));
        assert_eq!(rt.get(hash_name("PlayerStatus.AssignableItem.Child")), Some(Val::Enum(hash_name("Bomb"))));
        assert_eq!(rt.get(hash_name("Morpha_DeleteWater")), Some(Val::Bool(true)));
        assert_eq!(rt.get(hash_name("GoronCity_LostWood_WallCrack_Broke")), Some(Val::Bool(false)));
        assert_eq!(rt.get(hash_name("DefeatedEnemyNum.Enemy_DungeonBoss_Morpha")), Some(Val::Int(1)));
        assert_eq!(rt.get(hash_name("Step_SageOfWater")), Some(Val::Enum(hash_name("Step07_2"))));
        assert_eq!(rt.get(hash_name("Step_SubEvent_AllBossBattle")), Some(Val::Enum(hash_name("Finish"))));
    }

    #[test]
    fn clear_syncs_gear_expansions_and_bottles_down() {
        let l: &FlagList = flag_list().unwrap();
        let mut s: Save = parse(&base_save_with(&[]), l).unwrap();
        let up: Json = json::parse(
            r#"{
                "age": "adult",
                "map": "HyruleField_Adult",
                "pos": [0, 0, 0],
                "items": ["Armor_Adult_Gauntlet_Silver", "Armor_Adult_Gauntlet_Gold", "Item_Scale_Gold", "Item_Ocarina_Time", "Item_Bottle", "Item_BombBag_Large"]
            }"#,
        )
        .unwrap();
        apply(&up, &mut s, l).unwrap();
        s.set(hash_name("PlayerStatus.EquipHandArmor"), &Val::Str("Armor_Adult_Gauntlet_Gold".into())).unwrap();
        let down: Json = json::parse(
            r#"{
                "age": "adult",
                "map": "HyruleField_Adult",
                "pos": [0, 0, 0],
                "clear": ["Armor_Adult_Gauntlet_Gold", "Item_Scale_Gold", "Item_Ocarina_Time", "Item_Bottle", "Item_BombBag_Large"]
            }"#,
        )
        .unwrap();
        apply(&down, &mut s, l).unwrap();
        assert_eq!(s.get(hash_name("PlayerStatus.LiftGrade")), Some(Val::Enum(hash_name("Middle"))));
        assert_eq!(s.get(hash_name("PlayerStatus.EquipHandArmor")), Some(Val::Str("Armor_Adult_Gauntlet_Silver".into())));
        assert_eq!(s.get(hash_name("PlayerStatus.DiveDepth")), Some(Val::Float(3.0)));
        assert_eq!(s.get(hash_name("PlayerStatus.EquipOcarina")), Some(Val::Str(String::new())));
        assert_eq!(s.get(hash_name("HavePreparedToPlayOcarina")), Some(Val::Bool(false)));
        assert_eq!(s.get(hash_name("PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid")), Some(Val::Bool(false)));
        assert_eq!(s.get(hash_name("PouchData.BottleA.StockNum")), Some(Val::Int(0)));
        assert_eq!(s.get(hash_name("PouchContentMaxNum.Bomb")), Some(Val::Int(0)));
        assert_eq!(s.get(hash_name("CurrentExpansionActor_Bomb")), Some(Val::Str(String::new())));

        let clear_last: Json = json::parse(
            r#"{
                "age": "adult",
                "map": "HyruleField_Adult",
                "pos": [0, 0, 0],
                "clear": ["Armor_Adult_Gauntlet_Silver"],
                "items": ["Item_Ocarina_Time"],
                "flags": {"HavePreparedToPlayOcarina": false}
            }"#,
        )
        .unwrap();
        apply(&clear_last, &mut s, l).unwrap();
        assert_eq!(s.get(hash_name("PlayerStatus.LiftGrade")), Some(Val::Enum(hash_name("None"))));
        assert_eq!(s.get(hash_name("PlayerStatus.EquipHandArmor")), Some(Val::Str(String::new())));
        assert_eq!(s.get(hash_name("HavePreparedToPlayOcarina")), Some(Val::Bool(false)));
    }

    #[test]
    fn key_where_and_forget_keys_match_game_names() {
        for (name, want) in [
            ("Obj_Pot_A_03@DodongoCavern_Static", (Some("DodongoCavern"), None)),
            ("Enemy_Skulltula_Gold@Market_Child_Static+2", (Some("Market"), Some("Child"))),
            ("X@HyruleField_Adult_Dynamic", (Some("HyruleField"), Some("Adult"))),
            ("X@KakarikoVillage_Adult_Alternative_Static-2", (Some("KakarikoVillage"), Some("Adult"))),
            ("X@GohmaStage_Static-2+2", (Some("GohmaStage"), None)),
            ("InstanceID@MapParam", (Some("MapParam"), None)),
            ("NoAt", (None, None)),
        ] {
            assert_eq!(key_where(Some(name)), want, "{name}");
        }
        assert_eq!(key_where(None), (None, None));

        let k_dodongo: u64 = 0x5252_5c43_ee28_591;
        let k_pot: u64 = 0x87a7_7eed_5eda_765a;
        let k_field: u64 = 0x2c02_e3c6_1157_3e3e;
        let k_market: u64 = 0x7c1a_0531_5f83_c34d;
        let k_market2: u64 = 0x7c1a_0531_5f83_c34f;
        let k_unnamed: u64 = 0x000b_0605_1a72_b7c6;
        let all: Vec<u64> = vec![k_dodongo, k_pot, k_field, k_market, k_market2, k_unnamed];

        let (rt_all, _, _, n_all): (Save, String, String, usize) = run_apply(
            r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":"ALL"}"#,
            &all,
        )
        .unwrap();
        assert_eq!(n_all, 6);
        assert!(rt_all.keys.is_empty());

        let (rt_dc, _, _, n_dc): (Save, String, String, usize) = run_apply(
            r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":["DodongoCavern","Market_Child","unnamed"]}"#,
            &all,
        )
        .unwrap();
        assert_eq!(n_dc, 5);
        assert_eq!(rt_dc.keys, vec![k_field]);

        let (rt_comma, _, _, n_comma): (Save, String, String, usize) = run_apply(
            r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":"Market, HyruleField_Adult"}"#,
            &all,
        )
        .unwrap();
        assert_eq!(n_comma, 3);
        assert!(!rt_comma.has_key(k_market) && !rt_comma.has_key(k_market2) && !rt_comma.has_key(k_field));
        assert!(rt_comma.has_key(k_pot));
    }

    #[test]
    fn refuses_invalid_recipes_and_preserves_invariants() {
        let k_pot: u64 = 0x87a7_7eed_5eda_765a;
        for (rec, needle) in [
            (r#"{"recipe_version":2,"age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "recipe_version"),
            (r#"{"banana":1,"age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "unknown recipe key"),
            (r#"{"time":1,"age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "time"),
            (r#"{"entrance":"x","age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "entrance"),
            (r#"{"spawn":0,"age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "spawn"),
            (r#"{"bottles":[],"age":"child","map":"KokiriForest_Child","pos":[0,0,0]}"#, "bottles"),
            (r#"{}"#, "age must be child or adult (missing)"),
            (r#"{}"#, "map is missing"),
            (r#"{}"#, "pos must be [x, y, z] (missing)"),
            (r#"{"age":"teen","map":"","pos":[1,2]}"#, "age must be child or adult"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"items":["Item_Nope"]}"#, "unknown item"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"items":["Item_Bomb"],"ammo":{"Item_Bomb":5}}"#, "without its bag"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"items":["Item_Bomb","Item_BombBag_Small"],"ammo":{"Item_Bomb":21}}"#, "above what the owned bag holds"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"ammo":{"Item_Bomb":5}}"#, "not in items"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"items":["Item_Hookshot"],"ammo":{"Item_Hookshot":5}}"#, "not an ammo item"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"worn":{"weapon":"Weapon_Sword_Kokiri"}}"#, "worn but not owned"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"worn":{"slot":"Bomb"}}"#, "worn but not owned"),
            (r#"{"age":"adult","map":"KokiriForest_Adult","pos":[0,0,0],"items":["Weapon_Range_SlingShot"],"worn":{"slot":"SlingShot"}}"#, "child only"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"hearts":4,"max_hearts":3}"#, "out of range"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"magic":10}"#, "above max_magic"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"rupees":1000}"#, "0 to 999"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"flags":{"IsGet.Item_Bomb":true}}"#, "item or player row"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"flags":{"Player_Pos":1}}"#, "unknown flag"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"flags":{"Player_Pos_For_Map":1}}"#, "unknown flag"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"flags":{"Step_SageOfWater":1}}"#, "only Bool and Int"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"flags":{"Morpha_DeleteWater":2}}"#, "on or off"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"steps":{"Step_SageOfWater":"Step99"}}"#, "not a value of Step_SageOfWater"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"steps":{"Morpha_DeleteWater":"Step01"}}"#, "unknown story row"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":"Nowhere"}"#, "DodongoCavern"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":"all,DodongoCavern"}"#, "stands alone"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":","}"#, "forget_keys is"),
            (r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"forget_keys":5}"#, "forget_keys is"),
        ] {
            let err: Error = run_apply(rec, &[k_pot]).unwrap_err();
            assert!(err.to_string().contains(needle), "{rec}: {err}");
        }

        let l: &FlagList = flag_list().unwrap();
        let mut s: Save = parse(&base_save_with(&[]), l).unwrap();
        s.set(hash_name("IsGet.Weapon_Sword_Kokiri"), &Val::Bool(true)).unwrap();
        s.set(hash_name("PlayerStatus.EquipWeapon"), &Val::Str("Weapon_Sword_Kokiri".into())).unwrap();
        let take_away: Json = json::parse(
            r#"{"age":"child","map":"KokiriForest_Child","pos":[0,0,0],"clear":"gear"}"#,
        )
        .unwrap();
        let err: Error = apply(&take_away, &mut s, l).unwrap_err();
        assert!(err.to_string().contains("the base wears it"), "{err}");
    }

    #[test]
    fn cli_writes_atomically_shrinks_by_8_per_forgotten_key_and_refuses_inplace() {
        let td: TempDir = TempDir::new("cli");
        let base_p: PB = td.0.join("base.sav");
        let rec_p: PB = td.0.join("rec.json");
        let out_p: PB = td.0.join("sub").join("out.sav");
        let k_pot: u64 = 0x87a7_7eed_5eda_765a;
        let k_unnamed: u64 = 0x000b_0605_1a72_b7c6;
        let base_bytes: Vec<u8> = base_save_with(&[k_pot, k_unnamed]);
        fs::write(&base_p, &base_bytes).unwrap();
        fs::write(
            &rec_p,
            r#"{"recipe_version":1,"age":"child","map":"KokiriForest_Child","pos":[1,2,3],"forget_keys":"DodongoCavern"}"#,
        )
        .unwrap();

        let args: Vec<String> = vec![
            "save-build".into(),
            "--recipe".into(),
            rec_p.to_string_lossy().into(),
            "--base".into(),
            base_p.to_string_lossy().into(),
            "--out".into(),
            out_p.to_string_lossy().into(),
        ];
        assert_eq!(format!("{:?}", crate::cli::run(&args)), format!("{:?}", ExitCode::SUCCESS));
        assert_eq!(fs::read(&base_p).unwrap(), base_bytes);
        let out_bytes: Vec<u8> = fs::read(&out_p).unwrap();
        assert_eq!(out_bytes.len(), base_bytes.len() - 8);
        let rt: Save = parse(&out_bytes, flag_list().unwrap()).unwrap();
        assert_eq!(rt.keys, vec![k_unnamed]);

        let inplace: Vec<String> = vec![
            "save-build".into(),
            "--recipe".into(),
            rec_p.to_string_lossy().into(),
            "--base".into(),
            base_p.to_string_lossy().into(),
            "--out".into(),
            td.0.join("sub").join("..").join("base.sav").to_string_lossy().into(),
        ];
        assert_eq!(format!("{:?}", crate::cli::run(&inplace)), format!("{:?}", ExitCode::from(2)));
        assert_eq!(fs::read(&base_p).unwrap(), base_bytes);

        let missing: Vec<String> = vec!["save-build".into()];
        assert_eq!(format!("{:?}", crate::cli::run(&missing)), format!("{:?}", ExitCode::from(2)));

        let nand_save: PB = td.0.join("nand").join("user").join("save").join("slot0");
        let ryu_save: PB = td.0.join("bis").join("user").join("save").join("00000001");
        fs::create_dir_all(&nand_save).unwrap();
        fs::create_dir_all(&ryu_save).unwrap();
        for dir in [&nand_save, &ryu_save] {
            let err_parent: Error = build(&rec_p, &base_p, &dir.join("sub").join("..").join("progress.sav")).unwrap_err();
            assert!(err_parent.to_string().contains("emulator save folder"), "{err_parent}");
            let err_cwd: Error = guard_paths_in(&base_p, P::new("progress.sav"), dir).unwrap_err();
            assert!(err_cwd.to_string().contains("emulator save folder"), "{err_cwd}");
            assert!(!dir.join("progress.sav").exists());
        }
        let err_ryu: Error = guard_paths(&base_p, &ryu_save.join("progress.sav")).unwrap_err();
        assert!(err_ryu.to_string().contains("emulator save folder"), "{err_ryu}");
    }
}
