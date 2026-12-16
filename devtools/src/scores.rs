use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind as IK;
use std::path::{Path as P, PathBuf as PB};
use std::sync::MutexGuard as MG;

use ootrr_core::json::{self, Json, Limits as JL};
use ootrr_core::settings::{Kind, Schema, Setting, Settings, Value, menu::menu_json, schema};
use ootrr_core::settings::model::{Cond as SC, Dep as SD};
use ootrr_web::error::{Fail, Hr};

use crate::gs;

const BIG: JL = JL { depth: 64, bytes: 1 << 30 };
pub const WEIGHTS_ENV: &str = "OOTRR_SCORE_WEIGHTS";
pub const WEIGHTS_FILE: &str = "setting_heat_entropy.json";
const WEIGHTS_VERSION: i64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Delta {
    pub entropy: i32,
    pub heat: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Knot {
    pub value: i64,
    pub entropy: i32,
    pub heat: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeightCategory {
    Pool,
    Keys,
    Topology,
    Gating,
    GoalsInfo,
    Heat,
    None,
}

impl WeightCategory {
    fn parse(s: &str) -> Option<WeightCategory> {
        match s {
            "pool" => Some(WeightCategory::Pool),
            "keys" => Some(WeightCategory::Keys),
            "topology" => Some(WeightCategory::Topology),
            "gating" => Some(WeightCategory::Gating),
            "goals_info" => Some(WeightCategory::GoalsInfo),
            "heat" => Some(WeightCategory::Heat),
            "none" => Some(WeightCategory::None),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            WeightCategory::Pool => "pool",
            WeightCategory::Keys => "keys",
            WeightCategory::Topology => "topology",
            WeightCategory::Gating => "gating",
            WeightCategory::GoalsInfo => "goals_info",
            WeightCategory::Heat => "heat",
            WeightCategory::None => "none",
        }
    }

    fn to_entropy_category(self) -> Option<EntropyCat> {
        match self {
            WeightCategory::Pool => Some(EntropyCat::Pool),
            WeightCategory::Keys => Some(EntropyCat::Keys),
            WeightCategory::Topology => Some(EntropyCat::Topology),
            WeightCategory::Gating => Some(EntropyCat::Gating),
            WeightCategory::GoalsInfo => Some(EntropyCat::GoalsInfo),
            WeightCategory::Heat | WeightCategory::None => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntropyCat {
    Pool,
    Keys,
    Topology,
    Gating,
    GoalsInfo,
}

impl EntropyCat {
    const ALL: [EntropyCat; 5] = [
        EntropyCat::Pool,
        EntropyCat::Keys,
        EntropyCat::Topology,
        EntropyCat::Gating,
        EntropyCat::GoalsInfo,
    ];

    fn index(self) -> usize {
        match self {
            EntropyCat::Pool => 0,
            EntropyCat::Keys => 1,
            EntropyCat::Topology => 2,
            EntropyCat::Gating => 3,
            EntropyCat::GoalsInfo => 4,
        }
    }

    fn id(self) -> &'static str {
        match self {
            EntropyCat::Pool => "pool",
            EntropyCat::Keys => "keys",
            EntropyCat::Topology => "topology",
            EntropyCat::Gating => "gating",
            EntropyCat::GoalsInfo => "goals_info",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    category: WeightCategory,
    options: Vec<(String, Delta)>,
    knots: Vec<Knot>,
    per_item: Option<Delta>,
    has_options: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeightsTable {
    version: i64,
    settings: BM<String, Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EvalScore {
    pub entropy: i64,
    pub raw_entropy: i64,
    pub heat: i64,
    pub raw_heat: i64,
    pub entropy_categories: [i64; 5],
}

#[derive(Clone, Debug)]
struct MenuLoc {
    major_idx: usize,
    major_id: String,
    major_label: String,
    heading: String,
    minor_idx: usize,
    minor_label: String,
    hidden: bool,
    has_view: bool,
}

#[derive(Clone, Copy)]
enum PresetVal {
    Bool(bool),
    Str(&'static str),
    Int(i64),
}

impl PresetVal {
    fn to_value(self) -> Value {
        match self {
            PresetVal::Bool(b) => Value::Bool(b),
            PresetVal::Str(s) => Value::s(s),
            PresetVal::Int(n) => Value::Int(n),
        }
    }
}

const MAX_HEAT_PAIRS: [(&str, PresetVal); 32] = [
    ("enemy_health", PresetVal::Int(500)),
    ("enemy_damage", PresetVal::Int(500)),
    ("enemy_speed", PresetVal::Int(200)),
    ("more_enemies", PresetVal::Int(1000)),
    ("damage_taken", PresetVal::Str("one_hit")),
    ("enemy_randomizer", PresetVal::Str("nightmare")),
    ("enemy_sizes", PresetVal::Str("wild")),
    ("enemy_sizes_health", PresetVal::Bool(true)),
    ("shorter_timers", PresetVal::Str("half")),
    ("shuffle_ice_traps", PresetVal::Bool(true)),
    ("ice_trap_count", PresetVal::Int(10)),
    ("no_heart_drops", PresetVal::Bool(true)),
    ("no_gossip_fairies", PresetVal::Bool(true)),
    ("no_ammo_drops", PresetVal::Bool(true)),
    ("lose_heart_on_death", PresetVal::Bool(true)),
    ("no_bottles_in_combat", PresetVal::Bool(true)),
    ("enemy_regen", PresetVal::Bool(true)),
    ("boss_minibosses", PresetVal::Bool(true)),
    ("boss_minions", PresetVal::Bool(true)),
    ("no_dupe_items", PresetVal::Bool(true)),
    ("enemies_respawn_sooner", PresetVal::Bool(true)),
    ("no_z_targeting", PresetVal::Bool(true)),
    ("fairy_helps_enemies", PresetVal::Bool(true)),
    ("enemy_backup", PresetVal::Bool(true)),
    ("enemy_gates", PresetVal::Bool(true)),
    ("cucco_revenge", PresetVal::Bool(true)),
    ("unbreakable_bowling_grass", PresetVal::Bool(true)),
    ("fireball_storms", PresetVal::Bool(true)),
    ("volvagia_roams", PresetVal::Bool(true)),
    ("mega_like_likes", PresetVal::Bool(true)),
    ("random_fuses", PresetVal::Bool(true)),
    ("harder_talon_cuccos", PresetVal::Bool(true)),
];

const MAX_ENTROPY_PAIRS: [(&str, PresetVal); 44] = [
    ("navi_return", PresetVal::Str("everywhere")),
    ("open_forest", PresetVal::Str("open")),
    ("random_start_location", PresetVal::Bool(true)),
    ("logic_rules", PresetVal::Str("no_logic")),
    ("shuffle_entrances", PresetVal::Str("dungeons")),
    ("boss_shuffle", PresetVal::Str("full")),
    ("grotto_shuffle", PresetVal::Bool(true)),
    ("starting_age", PresetVal::Str("random")),
    ("shuffle_pots", PresetVal::Str("all")),
    ("shuffle_skulltulas", PresetVal::Str("all")),
    ("shuffle_rocks", PresetVal::Str("all")),
    ("shuffle_shops", PresetVal::Str("deals_8")),
    ("shopsanity_prices", PresetVal::Str("giant")),
    ("shuffle_freestanding_items", PresetVal::Str("all")),
    ("shuffle_grass", PresetVal::Str("all")),
    ("shuffle_silver_rupees", PresetVal::Bool(true)),
    ("shuffle_crates", PresetVal::Str("all")),
    ("triforce_hunt", PresetVal::Bool(true)),
    ("triforce_count_per_world", PresetVal::Int(100)),
    ("triforce_hunt_ganon", PresetVal::Bool(true)),
    ("shuffle_master_sword", PresetVal::Bool(true)),
    ("shuffle_child_wallet", PresetVal::Bool(true)),
    ("adult_trade_shuffle", PresetVal::Bool(true)),
    ("shuffle_treasure_reward", PresetVal::Str("keys")),
    ("shuffle_beehives", PresetVal::Bool(true)),
    ("shuffle_cows", PresetVal::Bool(true)),
    ("shuffle_scrubs_b", PresetVal::Bool(true)),
    ("shuffle_100_gs_reward", PresetVal::Bool(true)),
    ("bombchu_bag", PresetVal::Str("one")),
    ("shuffle_smallkeys", PresetVal::Str("keysanity")),
    ("shuffle_bosskeys", PresetVal::Str("keysanity")),
    ("shuffle_ganon_bosskey", PresetVal::Str("lacs_dungeons")),
    ("shuffle_mapcompass", PresetVal::Str("keysanity")),
    ("shuffle_dungeon_rewards", PresetVal::Str("anywhere")),
    ("shuffle_boss_souls", PresetVal::Str("dungeons")),
    ("shuffle_ganon_soul", PresetVal::Bool(true)),
    ("shuffle_songs", PresetVal::Str("anywhere")),
    ("fairy_prices", PresetVal::Str("wallet")),
    ("skull_repeat_shops", PresetVal::Str("giant")),
    ("bombchus_in_logic", PresetVal::Bool(true)),
    ("blue_fire_arrows", PresetVal::Bool(true)),
    ("sunlight_arrows", PresetVal::Bool(true)),
    ("night_skulls_suns_song", PresetVal::Bool(true)),
    ("bridge", PresetVal::Str("dungeons")),
];

const CATEGORIES: [(&str, &str, bool); 7] = [
    ("pool", "Pool & Checks", true),
    ("keys", "Keys & Routing", true),
    ("topology", "Topology & Logic", true),
    ("gating", "Gating & Loadout", true),
    ("goals_info", "Goals & Scouting", true),
    ("heat", "Heat", false),
    ("none", "None", false),
];

fn weights_path_with(data_dir: Option<&P>, env_val: Option<&OsStr>) -> Option<PB> {
    if let Some(v) = env_val.filter(|x| !x.is_empty()) {
        return Some(PB::from(v));
    }
    data_dir.map(|d| d.join(WEIGHTS_FILE))
}

fn menu_locations(sch: &Schema) -> HM<String, MenuLoc> {
    let menu: Json = menu_json(sch);
    let mut out: HM<String, MenuLoc> = HM::new();
    let pages: &[Json] = menu.as_arr().unwrap_or(&[]);
    for (major_idx, page) in pages.iter().enumerate() {
        let major_id: String = page.get("id").and_then(Json::as_str).unwrap_or("other").to_string();
        let major_label: String = page.get("label").and_then(Json::as_str).unwrap_or("Unsorted").to_string();
        let heading: String = page.get("heading").and_then(Json::as_str).unwrap_or("In Dev").to_string();
        let sections: &[Json] = page.get("sections").and_then(Json::as_arr).unwrap_or(&[]);
        for (minor_idx, sec) in sections.iter().enumerate() {
            let minor_label: String = sec.get("label").and_then(Json::as_str).unwrap_or("").to_string();
            let mut view_ids: BS<&str> = BS::new();
            for it in sec.get("items").and_then(Json::as_arr).unwrap_or(&[]) {
                if let Some(id) = it.get("id").and_then(Json::as_str)
                    && it.get("view").is_some_and(|v| !matches!(v, Json::Null))
                {
                    view_ids.insert(id);
                }
            }
            for (field, hidden) in [("ids", false), ("hidden", true)] {
                let ids: &[Json] = sec.get(field).and_then(Json::as_arr).unwrap_or(&[]);
                for item in ids {
                    if let Some(id) = item.as_str() {
                        let has_view: bool = !hidden && view_ids.contains(id);
                        out.entry(id.to_string()).or_insert_with(|| MenuLoc {
                            major_idx,
                            major_id: major_id.clone(),
                            major_label: major_label.clone(),
                            heading: heading.clone(),
                            minor_idx,
                            minor_label: minor_label.clone(),
                            hidden,
                            has_view,
                        });
                    }
                }
            }
        }
    }
    out
}

fn set_len(v: &Value) -> i64 {
    match v {
        Value::Set(xs) => xs.len() as i64,
        _ => 0,
    }
}

fn option_json(value: &str, label: &str, tip: &str, hidden: bool, is_default: bool) -> Json {
    Json::obj()
        .with("value", value.into())
        .with("label", label.into())
        .with("tip", tip.into())
        .with("hidden", Json::Bool(hidden))
        .with("is_default", Json::Bool(is_default))
}

fn dep_value_label(on: Option<&Setting>, v: &Value) -> String {
    match v {
        Value::Bool(true) => "On".to_string(),
        Value::Bool(false) => "Off".to_string(),
        Value::Str(s) => on
            .and_then(|st| st.choices.iter().find(|c| c.id == *s))
            .map_or_else(|| s.clone(), |c| c.label.clone()),
        Value::Int(n) => n.to_string(),
        Value::Set(xs) => {
            if xs.is_empty() {
                "None".to_string()
            } else {
                xs.iter()
                    .map(|s| {
                        on.and_then(|st| st.choices.iter().find(|c| c.id == *s))
                            .map_or(s.as_str(), |c| c.label.as_str())
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }
}

fn format_dep(sch: &Schema, dep: &SD) -> String {
    let on: Option<&Setting> = sch.get(&dep.on);
    let label: &str = on.map_or(dep.on.as_str(), |st| st.label.as_str());
    match &dep.cond {
        SC::Is(v) => format!("{label} is {}", dep_value_label(on, v)),
        SC::IsNot(v) => format!("{label} is not {}", dep_value_label(on, v)),
        SC::In(vs) => {
            let parts: Vec<String> = vs.iter().map(|v| dep_value_label(on, v)).collect();
            format!("{label} is {}", parts.join(" or "))
        }
    }
}

fn setting_catalog_json(sch: &Schema, st: &Setting, loc: &MenuLoc) -> Json {
    let deps: Vec<Json> = st.deps.iter().map(|d| Json::from(format_dep(sch, d))).collect();
    let unsupported: bool = ootrr_core::slice::support::not_yet(&st.id);
    let mut row: Json = Json::obj()
        .with("id", st.id.as_str().into())
        .with("num", Json::Int(i64::from(st.num)))
        .with("label", st.label.as_str().into())
        .with("tip", st.tip.as_str().into())
        .with("kind", st.kind.name().into())
        .with("tag", st.tag.name().into())
        .with("group", st.group.as_str().into())
        .with("legacy", Json::Bool(st.legacy))
        .with("unsupported", Json::Bool(unsupported))
        .with("deps", Json::Arr(deps))
        .with("default", st.default.to_json())
        .with("heading", loc.heading.as_str().into())
        .with("major", loc.major_label.as_str().into())
        .with("major_id", loc.major_id.as_str().into())
        .with("major_idx", Json::Int(loc.major_idx as i64))
        .with("minor", loc.minor_label.as_str().into())
        .with("minor_idx", Json::Int(loc.minor_idx as i64))
        .with("hidden", Json::Bool(loc.hidden))
        .with("has_view", Json::Bool(loc.has_view));
    match st.kind {
        Kind::Toggle => {
            let def: bool = matches!(st.default, Value::Bool(true));
            let opts: Vec<Json> = vec![
                option_json("false", "Off", "", false, !def),
                option_json("true", "On", "", false, def),
            ];
            row.put("options", Json::Arr(opts));
        }
        Kind::Choice => {
            let opts: Vec<Json> = st
                .choices
                .iter()
                .map(|c| {
                    let is_def: bool = matches!(&st.default, Value::Str(d) if d == &c.id);
                    option_json(&c.id, &c.label, &c.tip, c.hidden, is_def)
                })
                .collect();
            row.put("options", Json::Arr(opts));
        }
        Kind::Multi => {
            let opts: Vec<Json> = st
                .choices
                .iter()
                .map(|c| {
                    let is_def: bool = matches!(&st.default, Value::Set(xs) if xs.iter().any(|x| x == &c.id));
                    option_json(&c.id, &c.label, &c.tip, c.hidden, is_def)
                })
                .collect();
            row.put("options", Json::Arr(opts));
            row.put("per_item", Json::Bool(true));
            row.put("default_count", Json::Int(set_len(&st.default)));
        }
        Kind::List => {
            row.put("per_item", Json::Bool(true));
            row.put("max_items", Json::Int(st.max_items as i64));
            row.put("default_count", Json::Int(set_len(&st.default)));
        }
        Kind::Number => {
            row.put("is_slider", Json::Bool(true));
            row.put("min", Json::Int(st.min));
            row.put("max", Json::Int(st.max));
            row.put("step", Json::Int(st.step));
            row.put("times", Json::Int(st.times));
            row.put("min_label", st.min_label.as_deref().map_or(Json::Null, Json::from));
        }
    }
    row
}

pub fn catalog() -> Json {
    let sch: &Schema = schema();
    let locs: HM<String, MenuLoc> = menu_locations(sch);
    let fallback: MenuLoc = MenuLoc {
        major_idx: usize::MAX,
        major_id: "other".to_string(),
        major_label: "Unsorted".to_string(),
        heading: "In Dev".to_string(),
        minor_idx: usize::MAX,
        minor_label: "Not placed yet".to_string(),
        hidden: false,
        has_view: false,
    };
    let mut rows: Vec<((usize, usize, u16), Json)> = Vec::with_capacity(sch.settings.len());
    for st in &sch.settings {
        let loc: &MenuLoc = locs.get(&st.id).unwrap_or(&fallback);
        let key: (usize, usize, u16) = (loc.major_idx, loc.minor_idx, st.num);
        rows.push((key, setting_catalog_json(sch, st, loc)));
    }
    rows.sort_by_key(|r| r.0);
    Json::Arr(rows.into_iter().map(|r| r.1).collect())
}

fn categories_json() -> Json {
    let items: Vec<Json> = CATEGORIES
        .iter()
        .map(|(id, label, is_entropy)| {
            Json::obj()
                .with("id", (*id).into())
                .with("label", (*label).into())
                .with("is_entropy", Json::Bool(*is_entropy))
        })
        .collect();
    Json::Arr(items)
}

fn build_preset(pairs: &[(&str, PresetVal)]) -> Settings {
    let sch: &Schema = schema();
    let mut s: Settings = Settings::default();
    for (k, v) in pairs {
        if sch.get(k).is_some() {
            let _ = s.set(k, v.to_value());
        }
    }
    match s.clone().finish() {
        Ok(done) => done,
        Err(_) => {
            s.normalize();
            s
        }
    }
}

fn max_heat_settings() -> Settings {
    build_preset(&MAX_HEAT_PAIRS)
}

fn max_entropy_settings() -> Settings {
    build_preset(&MAX_ENTROPY_PAIRS)
}

fn enabled_settings_map(s: &Settings) -> Json {
    let mut norm: Settings = s.clone();
    norm.normalize();
    let mut out: Json = Json::obj();
    for st in &schema().settings {
        if !norm.is_enabled(&st.id) {
            continue;
        }
        if let Some(v) = norm.get(&st.id) {
            out.put(&st.id, v.to_json());
        }
    }
    out
}

fn presets_json() -> Json {
    let def: Settings = Settings::default();
    let mh: Settings = max_heat_settings();
    let me: Settings = max_entropy_settings();
    Json::obj()
        .with("default", enabled_settings_map(&def))
        .with("max_heat", enabled_settings_map(&mh))
        .with("max_entropy", enabled_settings_map(&me))
}

fn lerp(x: i64, x0: i64, y0: i32, x1: i64, y1: i32) -> i32 {
    if x0 == x1 {
        return y0;
    }
    let num: i128 = (i128::from(x) - i128::from(x0)) * i128::from(y1 - y0);
    let den: i128 = i128::from(x1) - i128::from(x0);
    let half: i128 = den / 2;
    let step: i128 = if num >= 0 { (num + half) / den } else { (num - half) / den };
    y0.saturating_add(step as i32)
}

pub fn eval_knots(knots: &[Knot], val: i64) -> Delta {
    let Some(first) = knots.first() else {
        return Delta::default();
    };
    if val <= first.value {
        return Delta { entropy: first.entropy, heat: first.heat };
    }
    let Some(last) = knots.last() else {
        return Delta::default();
    };
    if val >= last.value {
        return Delta { entropy: last.entropy, heat: last.heat };
    }
    for pair in knots.windows(2) {
        let a: Knot = pair[0];
        let b: Knot = pair[1];
        if val >= a.value && val <= b.value {
            return Delta {
                entropy: lerp(val, a.value, a.entropy, b.value, b.entropy),
                heat: lerp(val, a.value, a.heat, b.value, b.heat),
            };
        }
    }
    Delta::default()
}

pub fn eval_entry(e: &Entry, v: &Value) -> Delta {
    match v {
        Value::Bool(b) => {
            let k: &str = if *b { "true" } else { "false" };
            e.options.iter().find(|(opt, _)| opt == k).map(|(_, d)| *d).unwrap_or_default()
        }
        Value::Str(s) => e.options.iter().find(|(opt, _)| opt == s).map(|(_, d)| *d).unwrap_or_default(),
        Value::Int(n) => eval_knots(&e.knots, *n),
        Value::Set(xs) => match e.per_item {
            Some(d) => {
                let n: i32 = i32::try_from(xs.len()).unwrap_or(i32::MAX);
                Delta {
                    entropy: d.entropy.saturating_mul(n),
                    heat: d.heat.saturating_mul(n),
                }
            }
            None => Delta::default(),
        },
    }
}

pub fn eval_settings(table: &WeightsTable, s: &Settings) -> EvalScore {
    let mut norm: Settings = s.clone();
    norm.normalize();
    let mut raw_entropy: i64 = 0;
    let mut raw_heat: i64 = 0;
    let mut cats: [i64; 5] = [0; 5];
    for st in &schema().settings {
        if !norm.is_enabled(&st.id) {
            continue;
        }
        let Some(entry) = table.settings.get(&st.id) else {
            continue;
        };
        let Some(val) = norm.get(&st.id) else {
            continue;
        };
        let d: Delta = eval_entry(entry, val);
        raw_heat += i64::from(d.heat);
        if d.entropy != 0 {
            let cat: EntropyCat = entry.category.to_entropy_category().unwrap_or(EntropyCat::Pool);
            let e64: i64 = i64::from(d.entropy);
            cats[cat.index()] += e64;
            raw_entropy += e64;
        }
    }
    EvalScore {
        entropy: raw_entropy.clamp(0, 100),
        raw_entropy,
        heat: raw_heat.clamp(0, 100),
        raw_heat,
        entropy_categories: cats,
    }
}

pub fn default_totals(table: &WeightsTable) -> EvalScore {
    eval_settings(table, &Settings::default())
}

pub fn max_totals(table: &WeightsTable) -> (EvalScore, EvalScore) {
    (
        eval_settings(table, &max_heat_settings()),
        eval_settings(table, &max_entropy_settings()),
    )
}

fn eval_score_json(ev: &EvalScore) -> Json {
    let mut cats: Json = Json::obj();
    for (i, cat) in EntropyCat::ALL.iter().enumerate() {
        cats.put(cat.id(), Json::Int(ev.entropy_categories[i]));
    }
    Json::obj()
        .with("heat", Json::Int(ev.heat))
        .with("raw_heat", Json::Int(ev.raw_heat))
        .with("entropy", Json::Int(ev.entropy))
        .with("raw_entropy", Json::Int(ev.raw_entropy))
        .with("entropy_categories", cats)
}

fn build_summary(table: &WeightsTable) -> Json {
    let sch: &Schema = schema();
    let sch_ids: BS<&str> = sch.settings.iter().map(|s| s.id.as_str()).collect();
    let tbl_ids: BS<&str> = table.settings.keys().map(String::as_str).collect();
    let missing_ids: Vec<&str> = sch_ids.difference(&tbl_ids).copied().collect();
    let unknown_ids: Vec<&str> = tbl_ids.difference(&sch_ids).copied().collect();
    let mapped_count: i64 = sch_ids.intersection(&tbl_ids).count() as i64;
    let def: EvalScore = default_totals(table);
    let (mh, me): (EvalScore, EvalScore) = max_totals(table);
    Json::obj()
        .with("schema_count", Json::Int(sch.settings.len() as i64))
        .with("weights_count", Json::Int(table.settings.len() as i64))
        .with("mapped_count", Json::Int(mapped_count))
        .with("missing_ids", Json::strs(missing_ids))
        .with("unknown_ids", Json::strs(unknown_ids))
        .with("default", eval_score_json(&def))
        .with("max_heat", eval_score_json(&mh))
        .with("max_entropy", eval_score_json(&me))
}

fn check_obj_keys<'a>(j: &'a Json, allowed: &[&str], ctx: &str) -> Hr<&'a [(String, Json)]> {
    let pairs: &[(String, Json)] = j.as_obj().ok_or_else(|| Fail::bad(&format!("{ctx} must be an object")))?;
    let mut seen: BS<&str> = BS::new();
    for (k, _) in pairs {
        if !seen.insert(k.as_str()) {
            return Err(Fail::bad(&format!("{ctx}: duplicate key {k}")));
        }
        if !allowed.contains(&k.as_str()) {
            return Err(Fail::bad(&format!("{ctx}: unknown key {k}")));
        }
    }
    Ok(pairs)
}

fn req_i32(obj: &Json, key: &str, ctx: &str) -> Hr<i32> {
    let n: i64 = obj
        .get(key)
        .and_then(Json::as_i64)
        .ok_or_else(|| Fail::bad(&format!("{ctx}: {key} must be an integer")))?;
    i32::try_from(n).map_err(|_| Fail::bad(&format!("{ctx}: {key} out of i32 range")))
}

fn parse_delta(j: &Json, ctx: &str) -> Hr<Delta> {
    let _pairs: &[(String, Json)] = check_obj_keys(j, &["entropy", "heat"], ctx)?;
    Ok(Delta {
        entropy: req_i32(j, "entropy", ctx)?,
        heat: req_i32(j, "heat", ctx)?,
    })
}

fn option_rank(st: Option<&Setting>, key: &str) -> (usize, usize) {
    let Some(s) = st else {
        return (1, 0);
    };
    match s.kind {
        Kind::Toggle => match key {
            "false" => (0, 0),
            "true" => (0, 1),
            _ => (1, 0),
        },
        Kind::Choice | Kind::Multi => match s.choice_index(key) {
            Some(i) => (0, i),
            None => (1, 0),
        },
        Kind::Number | Kind::List => (1, 0),
    }
}

fn normalize_options(id: &str, opts: &mut Vec<(String, Delta)>) {
    let st: Option<&Setting> = schema().get(id);
    if st.is_none() {
        return;
    }
    opts.sort_by(|a, b| {
        let ra: (usize, usize) = option_rank(st, &a.0);
        let rb: (usize, usize) = option_rank(st, &b.0);
        ra.cmp(&rb).then_with(|| a.0.cmp(&b.0))
    });
}

fn parse_entry(id: &str, row: &Json) -> Hr<Entry> {
    let _pairs: &[(String, Json)] = check_obj_keys(row, &["category", "options", "knots", "per_item"], id)?;
    let cat_str: &str = row
        .get("category")
        .and_then(Json::as_str)
        .ok_or_else(|| Fail::bad(&format!("{id}: missing string category")))?;
    let category: WeightCategory = WeightCategory::parse(cat_str)
        .ok_or_else(|| Fail::bad(&format!("{id}: invalid category {cat_str}")))?;
    let mut options: Vec<(String, Delta)> = Vec::new();
    let has_options: bool = row.get("options").is_some();
    if let Some(opts_j) = row.get("options") {
        let opt_pairs: &[(String, Json)] = opts_j
            .as_obj()
            .ok_or_else(|| Fail::bad(&format!("{id}: options must be an object")))?;
        let mut seen_opts: BS<&str> = BS::new();
        for (k, v) in opt_pairs {
            if !seen_opts.insert(k.as_str()) {
                return Err(Fail::bad(&format!("{id}: duplicate option {k}")));
            }
            let ctx: String = format!("{id}.options.{k}");
            let d: Delta = parse_delta(v, &ctx)?;
            options.push((k.clone(), d));
        }
        normalize_options(id, &mut options);
    }
    let mut knots: Vec<Knot> = Vec::new();
    if let Some(knots_j) = row.get("knots") {
        let arr: &[Json] = knots_j
            .as_arr()
            .ok_or_else(|| Fail::bad(&format!("{id}: knots must be an array")))?;
        if arr.is_empty() {
            return Err(Fail::bad(&format!("{id}: knots must not be empty")));
        }
        let mut seen_vals: BS<i64> = BS::new();
        for (i, item) in arr.iter().enumerate() {
            let ctx: String = format!("{id}.knots[{i}]");
            let _k_pairs: &[(String, Json)] = check_obj_keys(item, &["value", "entropy", "heat"], &ctx)?;
            let value: i64 = item
                .get("value")
                .and_then(Json::as_i64)
                .ok_or_else(|| Fail::bad(&format!("{ctx}: value must be an integer")))?;
            if !seen_vals.insert(value) {
                return Err(Fail::bad(&format!("{id}: duplicate knot value {value}")));
            }
            let entropy: i32 = req_i32(item, "entropy", &ctx)?;
            let heat: i32 = req_i32(item, "heat", &ctx)?;
            knots.push(Knot { value, entropy, heat });
        }
        knots.sort_by_key(|k| k.value);
    }
    let per_item: Option<Delta> = match row.get("per_item") {
        Some(v) => Some(parse_delta(v, &format!("{id}.per_item"))?),
        None => None,
    };
    if !knots.is_empty() && !options.is_empty() {
        return Err(Fail::bad(&format!("{id}: cannot have both knots and options")));
    }
    if !knots.is_empty() && per_item.is_some() {
        return Err(Fail::bad(&format!("{id}: cannot have both knots and per_item")));
    }
    let keep_options: bool = has_options || knots.is_empty();
    Ok(Entry {
        category,
        options,
        knots,
        per_item,
        has_options: keep_options,
    })
}

fn parse_weights_table(j: &Json) -> Hr<WeightsTable> {
    let _top: &[(String, Json)] = check_obj_keys(j, &["version", "settings"], "weights")?;
    let version: i64 = j
        .get("version")
        .and_then(Json::as_i64)
        .ok_or_else(|| Fail::bad("version must be an integer"))?;
    if version != WEIGHTS_VERSION {
        return Err(Fail::bad(&format!("weights version must be {WEIGHTS_VERSION}")));
    }
    let rows: &[(String, Json)] = j
        .get("settings")
        .and_then(Json::as_obj)
        .ok_or_else(|| Fail::bad("settings must be an object"))?;
    let mut settings: BM<String, Entry> = BM::new();
    for (id, row) in rows {
        if id.is_empty() {
            return Err(Fail::bad("setting id must not be empty"));
        }
        if settings.contains_key(id) {
            return Err(Fail::bad(&format!("duplicate setting id {id}")));
        }
        let entry: Entry = parse_entry(id, row)?;
        settings.insert(id.clone(), entry);
    }
    Ok(WeightsTable { version, settings })
}

#[cfg(test)]
pub fn validate_weights(j: &Json) -> Hr<()> {
    let _table: WeightsTable = parse_weights_table(j)?;
    Ok(())
}

fn delta_json(d: Delta) -> Json {
    Json::obj()
        .with("entropy", Json::Int(i64::from(d.entropy)))
        .with("heat", Json::Int(i64::from(d.heat)))
}

fn entry_to_json(e: &Entry) -> Json {
    let mut out: Json = Json::obj().with("category", e.category.id().into());
    if !e.knots.is_empty() {
        let ks: Vec<Json> = e
            .knots
            .iter()
            .map(|k| {
                Json::obj()
                    .with("value", Json::Int(k.value))
                    .with("entropy", Json::Int(i64::from(k.entropy)))
                    .with("heat", Json::Int(i64::from(k.heat)))
            })
            .collect();
        out.put("knots", Json::Arr(ks));
    } else if e.has_options || !e.options.is_empty() || e.per_item.is_some() {
        let mut opts: Json = Json::obj();
        for (k, d) in &e.options {
            opts.put(k, delta_json(*d));
        }
        out.put("options", opts);
    }
    if let Some(d) = e.per_item {
        out.put("per_item", delta_json(d));
    }
    out
}

fn table_to_json(t: &WeightsTable) -> Json {
    let mut settings_j: Json = Json::obj();
    for (id, entry) in &t.settings {
        settings_j.put(id, entry_to_json(entry));
    }
    Json::obj()
        .with("version", Json::Int(t.version))
        .with("settings", settings_j)
}

fn empty_table() -> WeightsTable {
    WeightsTable { version: WEIGHTS_VERSION, settings: BM::new() }
}

fn load_response(
    found: bool,
    weights_path_str: &str,
    error: Option<String>,
    table: &WeightsTable,
) -> Json {
    Json::obj()
        .with("found", Json::Bool(found))
        .with("weights_path", weights_path_str.into())
        .with("error", error.map_or(Json::Null, Json::from))
        .with("version", Json::Int(table.version))
        .with("settings_count", Json::Int(table.settings.len() as i64))
        .with("weights", table_to_json(table))
        .with("catalog", catalog())
        .with("categories", categories_json())
        .with("presets", presets_json())
        .with("summary", build_summary(table))
}

pub fn load(data_dir: Option<&P>) -> Hr<Json> {
    load_from(data_dir, std::env::var_os(WEIGHTS_ENV).as_deref())
}

fn load_from(data_dir: Option<&P>, env_val: Option<&OsStr>) -> Hr<Json> {
    let Some(path): Option<PB> = weights_path_with(data_dir, env_val) else {
        let msg: String = format!(
            "no Data Folder set ({WEIGHTS_FILE} not found; switch Data Folder in Settings or save to create it)"
        );
        return Ok(load_response(false, "", Some(msg), &empty_table()));
    };
    let shown: String = gs::shown(&path);
    let text: String = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == IK::NotFound => {
            let msg: String = format!("{shown} not found; switch Data Folder in Settings or save to create it");
            return Ok(load_response(false, &shown, Some(msg), &empty_table()));
        }
        Err(e) => {
            return Err(Fail::new(500, &format!("failed to read {shown}: {e}")));
        }
    };
    let parsed: Json = json::parse_with(&text, &BIG)
        .map_err(|e| Fail::new(422, &format!("{shown}: {e}")))?;
    let table: WeightsTable = parse_weights_table(&parsed)
        .map_err(|f| Fail::new(422, &format!("{shown}: {}", f.msg)))?;
    Ok(load_response(true, &shown, None, &table))
}

fn default_write_rename(tmp: &P, dst: &P, text: &str) -> Hr<()> {
    fs::write(tmp, text.as_bytes())
        .map_err(|e| Fail::new(500, &format!("failed to write {}: {e}", tmp.display())))?;
    fs::rename(tmp, dst)
        .map_err(|e| Fail::new(500, &format!("failed to save {}: {e}", dst.display())))?;
    Ok(())
}

pub fn save(data_dir: Option<&P>, body: &Json) -> Hr<Json> {
    save_with(data_dir, body, default_write_rename)
}

#[cfg(test)]
pub fn save_with<F: FnMut(&P, &P, &str) -> Hr<()>>(
    data_dir: Option<&P>,
    body: &Json,
    write_rename: F,
) -> Hr<Json> {
    save_from(data_dir, std::env::var_os(WEIGHTS_ENV).as_deref(), body, write_rename)
}

#[cfg(not(test))]
fn save_with<F: FnMut(&P, &P, &str) -> Hr<()>>(
    data_dir: Option<&P>,
    body: &Json,
    write_rename: F,
) -> Hr<Json> {
    save_from(data_dir, std::env::var_os(WEIGHTS_ENV).as_deref(), body, write_rename)
}

fn save_from<F: FnMut(&P, &P, &str) -> Hr<()>>(
    data_dir: Option<&P>,
    env_val: Option<&OsStr>,
    body: &Json,
    mut write_rename: F,
) -> Hr<Json> {
    let path: PB = weights_path_with(data_dir, env_val)
        .ok_or_else(|| Fail::new(404, "no Data Folder or OOTRR_SCORE_WEIGHTS configured"))?;
    let doc: &Json = if body.get("version").is_none() && body.get("settings").is_none() {
        body.get("weights").unwrap_or(body)
    } else {
        body
    };
    let mut table: WeightsTable = parse_weights_table(doc)?;
    let _guard: MG<'_, ()> = crate::data_lock::hold();
    let shown: String = gs::shown(&path);
    match fs::read_to_string(&path) {
        Ok(existing_text) => {
            if let Ok(existing_json) = json::parse_with(&existing_text, &BIG)
                && let Some(rows) = existing_json.get("settings").and_then(Json::as_obj)
            {
                let sch: &Schema = schema();
                for (k, raw_entry) in rows {
                    if !table.settings.contains_key(k)
                        && sch.get(k).is_none()
                        && let Ok(parsed_entry) = parse_entry(k, raw_entry)
                    {
                        table.settings.insert(k.clone(), parsed_entry);
                    }
                }
            }
        }
        Err(e) if e.kind() == IK::NotFound => {}
        Err(e) => {
            return Err(Fail::new(500, &format!("failed to read {shown}: {e}")));
        }
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty() && !p.is_dir()) {
        fs::create_dir_all(parent)
            .map_err(|e| Fail::new(500, &format!("failed to create {}: {e}", parent.display())))?;
    }
    let out_json: Json = table_to_json(&table);
    let mut formatted: String = out_json.pretty();
    formatted.push('\n');
    let tmp: PB = path.with_extension("json.tmp");
    if let Err(e) = write_rename(&tmp, &path, &formatted) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let verify_text: String = fs::read_to_string(&path)
        .map_err(|e| Fail::new(500, &format!("failed to verify saved {shown}: {e}")))?;
    let verify_json: Json = json::parse_with(&verify_text, &BIG)
        .map_err(|e| Fail::new(500, &format!("saved {shown} failed JSON verification: {e}")))?;
    let verify_table: WeightsTable = parse_weights_table(&verify_json)
        .map_err(|f| Fail::new(500, &format!("saved {shown} failed validation: {}", f.msg)))?;
    let summary: Json = build_summary(&verify_table);
    Ok(Json::obj()
        .with("ok", true.into())
        .with("weights_path", shown.into())
        .with("version", Json::Int(verify_table.version))
        .with("settings_count", Json::Int(verify_table.settings.len() as i64))
        .with("summary", summary)
        .with("weights", table_to_json(&verify_table)))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PB);

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let seq: u64 = SEQ.fetch_add(1, Ordering::Relaxed);
            let d: PB = std::env::temp_dir().join(format!("ootrr-scores-{tag}-{}-{seq}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            TempDir(d)
        }

        fn path(&self) -> &P {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn env_weights_file() -> Option<PB> {
        let p: PB = PB::from(std::env::var_os(WEIGHTS_ENV).filter(|v| !v.is_empty())?);
        p.is_file().then_some(p)
    }

    fn synthetic_full_table_json() -> Json {
        let mut settings_j: Json = Json::obj();
        for st in &schema().settings {
            let mut entry: Json = Json::obj().with("category", "none".into());
            match st.kind {
                Kind::Toggle => {
                    entry.put(
                        "options",
                        Json::obj()
                            .with("false", delta_json(Delta::default()))
                            .with("true", delta_json(Delta::default())),
                    );
                }
                Kind::Choice => {
                    let mut opts: Json = Json::obj();
                    for c in &st.choices {
                        opts.put(&c.id, delta_json(Delta::default()));
                    }
                    entry.put("options", opts);
                }
                Kind::Multi | Kind::List => {
                    entry.put("options", Json::obj());
                    entry.put("per_item", delta_json(Delta::default()));
                }
                Kind::Number => {
                    let k: Json = Json::obj()
                        .with("value", st.default.to_json())
                        .with("entropy", Json::Int(0))
                        .with("heat", Json::Int(0));
                    entry.put("knots", Json::Arr(vec![k]));
                }
            }
            settings_j.put(&st.id, entry);
        }
        settings_j.put(
            "enemy_health",
            Json::obj()
                .with("category", "heat".into())
                .with(
                    "knots",
                    Json::Arr(vec![
                        Json::obj().with("value", Json::Int(25)).with("entropy", Json::Int(0)).with("heat", Json::Int(-10)),
                        Json::obj().with("value", Json::Int(100)).with("entropy", Json::Int(0)).with("heat", Json::Int(0)),
                        Json::obj().with("value", Json::Int(500)).with("entropy", Json::Int(0)).with("heat", Json::Int(100)),
                    ]),
                ),
        );
        settings_j.put(
            "shuffle_pots",
            Json::obj()
                .with("category", "pool".into())
                .with(
                    "options",
                    Json::obj()
                        .with("off", delta_json(Delta::default()))
                        .with("overworld", delta_json(Delta { entropy: 10, heat: 0 }))
                        .with("dungeons", delta_json(Delta { entropy: 20, heat: 0 }))
                        .with("all", delta_json(Delta { entropy: 100, heat: 0 })),
                ),
        );
        Json::obj()
            .with("version", Json::Int(1))
            .with("settings", settings_j)
    }

    #[test]
    fn weights_path_prefers_non_empty_env_and_falls_back_to_data_dir() {
        let dir: &P = P::new("data_folder");
        assert_eq!(weights_path_with(Some(dir), None), Some(dir.join(WEIGHTS_FILE)));
        assert_eq!(weights_path_with(Some(dir), Some(OsStr::new(""))), Some(dir.join(WEIGHTS_FILE)));
        assert_eq!(
            weights_path_with(Some(dir), Some(OsStr::new("override.json"))),
            Some(PB::from("override.json"))
        );
        assert_eq!(weights_path_with(None, None), None);
        assert_eq!(
            weights_path_with(None, Some(OsStr::new("only_env.json"))),
            Some(PB::from("only_env.json"))
        );
    }

    #[test]
    fn catalog_covers_every_schema_setting_with_expected_fields_and_stable_order() {
        let sch: &Schema = schema();
        let cat: Json = catalog();
        let rows: &[Json] = cat.as_arr().unwrap();
        assert_eq!(rows.len(), sch.settings.len());

        let mut seen_ids: BS<&str> = BS::new();
        let mut prev_key: (i64, i64, i64) = (-1, -1, -1);
        let mut seen_kinds: BS<&str> = BS::new();
        for row in rows {
            let id: &str = row.get("id").and_then(Json::as_str).unwrap();
            assert!(seen_ids.insert(id), "duplicate catalog id {id}");
            let st: &Setting = sch.get(id).unwrap();
            let major_idx: i64 = row.get("major_idx").and_then(Json::as_i64).unwrap();
            let minor_idx: i64 = row.get("minor_idx").and_then(Json::as_i64).unwrap();
            let num: i64 = row.get("num").and_then(Json::as_i64).unwrap();
            assert_eq!(num, i64::from(st.num));
            let key: (i64, i64, i64) = (major_idx, minor_idx, num);
            assert!(key >= prev_key, "out of order at {id}: {key:?} < {prev_key:?}");
            prev_key = key;

            for req in ["label", "tip", "kind", "tag", "group", "default", "heading", "major", "major_id", "minor"] {
                assert!(row.get(req).is_some(), "{id} missing {req}");
            }
            assert!(row.get("hidden").and_then(Json::as_bool).is_some());
            assert_eq!(row.get("tag").and_then(Json::as_str), Some(st.tag.name()), "{id} tag");
            assert_eq!(row.get("group").and_then(Json::as_str), Some(st.group.as_str()), "{id} group");
            assert_eq!(row.get("legacy").and_then(Json::as_bool), Some(st.legacy), "{id} legacy");
            assert_eq!(
                row.get("unsupported").and_then(Json::as_bool),
                Some(ootrr_core::slice::support::not_yet(&st.id)),
                "{id} unsupported"
            );
            let deps: &[Json] = row.get("deps").and_then(Json::as_arr).unwrap();
            assert_eq!(deps.len(), st.deps.len(), "{id} deps len");
            for d in deps {
                assert!(d.as_str().is_some_and(|s| !s.is_empty()), "{id} empty dep");
            }
            assert!(row.get("has_view").and_then(Json::as_bool).is_some(), "{id} has_view");

            let kind: &str = row.get("kind").and_then(Json::as_str).unwrap();
            assert_eq!(kind, st.kind.name());
            seen_kinds.insert(kind);
            match st.kind {
                Kind::Toggle => {
                    let opts: &[Json] = row.get("options").and_then(Json::as_arr).unwrap();
                    assert_eq!(opts.len(), 2);
                    assert_eq!(opts[0].get("value").and_then(Json::as_str), Some("false"));
                    assert_eq!(opts[0].get("label").and_then(Json::as_str), Some("Off"));
                    assert_eq!(opts[1].get("value").and_then(Json::as_str), Some("true"));
                    assert_eq!(opts[1].get("label").and_then(Json::as_str), Some("On"));
                    let def_count: usize = opts.iter().filter(|o| o.get("is_default").and_then(Json::as_bool) == Some(true)).count();
                    assert_eq!(def_count, 1);
                }
                Kind::Choice => {
                    let opts: &[Json] = row.get("options").and_then(Json::as_arr).unwrap();
                    assert_eq!(opts.len(), st.choices.len());
                    let def_count: usize = opts.iter().filter(|o| o.get("is_default").and_then(Json::as_bool) == Some(true)).count();
                    assert_eq!(def_count, 1);
                }
                Kind::Multi => {
                    let opts: &[Json] = row.get("options").and_then(Json::as_arr).unwrap();
                    assert_eq!(opts.len(), st.choices.len());
                    assert_eq!(row.get("per_item"), Some(&Json::Bool(true)));
                    assert!(row.get("default_count").and_then(Json::as_i64).is_some());
                }
                Kind::List => {
                    assert_eq!(row.get("per_item"), Some(&Json::Bool(true)));
                    assert_eq!(row.get("max_items").and_then(Json::as_i64), Some(st.max_items as i64));
                    assert!(row.get("default_count").and_then(Json::as_i64).is_some());
                }
                Kind::Number => {
                    assert_eq!(row.get("is_slider"), Some(&Json::Bool(true)));
                    assert_eq!(row.get("min").and_then(Json::as_i64), Some(st.min));
                    assert_eq!(row.get("max").and_then(Json::as_i64), Some(st.max));
                    assert_eq!(row.get("step").and_then(Json::as_i64), Some(st.step));
                    assert_eq!(row.get("times").and_then(Json::as_i64), Some(st.times));
                    assert!(row.get("min_label").is_some());
                }
            }
        }
        for k in ["toggle", "choice", "number", "multi", "list"] {
            assert!(seen_kinds.contains(k), "missing kind {k}");
        }
        let eh: &Json = rows.iter().find(|r| r.get("id").and_then(Json::as_str) == Some("enemy_health")).unwrap();
        assert_eq!(eh.get("min_label").and_then(Json::as_str), Some("Insta-Kill"));
        assert_eq!(eh.get("has_view"), Some(&Json::Bool(false)));
        let scrub_b: &Json = rows.iter().find(|r| r.get("id").and_then(Json::as_str) == Some("shuffle_scrubs_b")).unwrap();
        assert_eq!(scrub_b.get("hidden"), Some(&Json::Bool(true)));
        assert_eq!(scrub_b.get("has_view"), Some(&Json::Bool(false)));

        let by_id = |target: &str| -> &Json {
            rows.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(target)).unwrap()
        };
        let lr: &Json = by_id("logic_rules");
        assert_eq!(lr.get("tag").and_then(Json::as_str), Some("core"));
        assert_eq!(lr.get("group").and_then(Json::as_str), Some("world"));
        assert_eq!(lr.get("legacy"), Some(&Json::Bool(false)));
        assert_eq!(lr.get("unsupported"), Some(&Json::Bool(false)));
        assert_eq!(lr.get("has_view"), Some(&Json::Bool(true)));
        assert_eq!(lr.get("deps"), Some(&Json::Arr(Vec::new())));

        let dot: &Json = by_id("open_door_of_time");
        assert_eq!(dot.get("legacy"), Some(&Json::Bool(true)));

        let bs_row: &Json = by_id("bridge_stones");
        assert_eq!(bs_row.get("unsupported"), Some(&Json::Bool(true)));
        assert_eq!(bs_row.get("deps"), Some(&Json::strs(["Rainbow Bridge is Spiritual Stones"])));

        let of_row: &Json = by_id("open_forest");
        assert_eq!(of_row.get("deps"), Some(&Json::strs(["Starting age is not Adult"])));

        let esc_row: &Json = by_id("door_of_time_escape");
        assert_eq!(esc_row.get("deps"), Some(&Json::strs(["Door of Time is Open or Closed - Song Only"])));
    }

    #[test]
    fn eval_knots_and_lerp_match_rust_rounding_parity() {
        let knots: Vec<Knot> = vec![
            Knot { value: 25, entropy: 0, heat: -10 },
            Knot { value: 100, entropy: 0, heat: 0 },
            Knot { value: 500, entropy: 0, heat: 8 },
        ];
        assert_eq!(eval_knots(&knots, 0).heat, -10);
        assert_eq!(eval_knots(&knots, 25).heat, -10);
        assert_eq!(eval_knots(&knots, 100).heat, 0);
        assert_eq!(eval_knots(&knots, 500).heat, 8);
        assert_eq!(eval_knots(&knots, 999).heat, 8);
        assert_eq!(eval_knots(&knots, 50).heat, -7);
        assert_eq!(eval_knots(&knots, 300).heat, 4);

        let odd_knots: Vec<Knot> = vec![
            Knot { value: 25, entropy: 0, heat: -10 },
            Knot { value: 100, entropy: 0, heat: 0 },
            Knot { value: 500, entropy: 0, heat: 9 },
        ];
        assert_eq!(eval_knots(&odd_knots, 300).heat, 5);

        let neg_slope: Vec<Knot> = vec![
            Knot { value: 0, entropy: 0, heat: 0 },
            Knot { value: 10, entropy: 0, heat: -5 },
        ];
        assert_eq!(eval_knots(&neg_slope, 5).heat, -3);
        assert_eq!(eval_knots(&neg_slope, 3).heat, -2);
        assert_eq!(eval_knots(&neg_slope, 2).heat, -1);
    }

    #[test]
    fn default_and_max_presets_score_zero_and_hundred() {
        assert!(max_heat_settings().finish().is_ok());
        assert!(max_entropy_settings().finish().is_ok());

        let presets: Json = presets_json();
        let def_map: &[(String, Json)] = presets.get("default").and_then(Json::as_obj).unwrap();
        let mh_map: &[(String, Json)] = presets.get("max_heat").and_then(Json::as_obj).unwrap();
        let me_map: &[(String, Json)] = presets.get("max_entropy").and_then(Json::as_obj).unwrap();
        assert!(!def_map.iter().any(|(k, _)| k == "ice_trap_count"));
        assert!(mh_map.iter().any(|(k, v)| k == "ice_trap_count" && v == &Json::Int(10)));
        assert!(me_map.iter().any(|(k, v)| k == "triforce_count_per_world" && v == &Json::Int(100)));
        for (k, _) in def_map.iter().chain(mh_map.iter()).chain(me_map.iter()) {
            assert!(schema().get(k).is_some(), "non-schema preset key {k}");
        }

        let synth: WeightsTable = parse_weights_table(&synthetic_full_table_json()).unwrap();
        let synth_def: EvalScore = default_totals(&synth);
        assert_eq!((synth_def.heat, synth_def.entropy), (0, 0));
        let (synth_mh, synth_me): (EvalScore, EvalScore) = max_totals(&synth);
        assert_eq!((synth_mh.heat, synth_mh.raw_heat), (100, 100));
        assert_eq!((synth_me.entropy, synth_me.raw_entropy), (100, 100));

        if let Some(real_path) = env_weights_file() {
            let raw: String = fs::read_to_string(&real_path).unwrap();
            let parsed: Json = json::parse_with(&raw, &BIG).unwrap();
            let real_table: WeightsTable = parse_weights_table(&parsed).unwrap();
            let def: EvalScore = default_totals(&real_table);
            assert_eq!(def.heat, 0);
            assert_eq!(def.raw_heat, 0);
            assert_eq!(def.entropy, 0);
            assert_eq!(def.raw_entropy, 0);
            assert_eq!(def.entropy_categories, [0, 0, 0, 0, 0]);

            let (mh, me): (EvalScore, EvalScore) = max_totals(&real_table);
            assert_eq!(mh.heat, 100);
            assert_eq!(mh.raw_heat, 100);
            assert_eq!(me.entropy, 100);
            assert_eq!(me.raw_entropy, 100);
            assert_eq!(me.entropy_categories.iter().sum::<i64>(), 100);

            let out_dir: TempDir = TempDir::new("roundtrip");
            let saved: Json = save_from(Some(out_dir.path()), None, &parsed, default_write_rename).unwrap();
            assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
            let saved_text: String = fs::read_to_string(out_dir.path().join(WEIGHTS_FILE)).unwrap();
            assert_eq!(saved_text.replace("\r\n", "\n"), raw.replace("\r\n", "\n"));
        } else {
            eprintln!("scores::tests: {WEIGHTS_ENV} unset; skipping optional external round-trip check");
        }
    }

    #[test]
    fn eval_entry_and_settings_clamp_and_route_categories_and_ignore_disabled() {
        let mut settings_j: Json = Json::obj();
        settings_j.put(
            "enemy_health",
            Json::obj().with("category", "heat".into()).with(
                "knots",
                Json::Arr(vec![
                    Json::obj().with("value", Json::Int(25)).with("entropy", Json::Int(0)).with("heat", Json::Int(-15)),
                    Json::obj().with("value", Json::Int(100)).with("entropy", Json::Int(0)).with("heat", Json::Int(0)),
                    Json::obj().with("value", Json::Int(500)).with("entropy", Json::Int(0)).with("heat", Json::Int(120)),
                ]),
            ),
        );
        settings_j.put(
            "starting_items",
            Json::obj()
                .with("category", "gating".into())
                .with("options", Json::obj())
                .with("per_item", delta_json(Delta { entropy: -2, heat: 1 })),
        );
        settings_j.put(
            "ice_trap_count",
            Json::obj().with("category", "heat".into()).with(
                "knots",
                Json::Arr(vec![
                    Json::obj().with("value", Json::Int(0)).with("entropy", Json::Int(0)).with("heat", Json::Int(0)),
                    Json::obj().with("value", Json::Int(10)).with("entropy", Json::Int(5)).with("heat", Json::Int(20)),
                ]),
            ),
        );
        settings_j.put(
            "no_heart_drops",
            Json::obj().with("category", "none".into()).with(
                "options",
                Json::obj()
                    .with("false", delta_json(Delta::default()))
                    .with("true", delta_json(Delta { entropy: 110, heat: 0 })),
            ),
        );
        let table: WeightsTable = parse_weights_table(
            &Json::obj().with("version", Json::Int(1)).with("settings", settings_j),
        )
        .unwrap();

        let mut low: Settings = Settings::default();
        low.set("enemy_health", Value::Int(25)).unwrap();
        low.set("starting_items", Value::set(&["ocarina", "bow", "hookshot"])).unwrap();
        low.set("ice_trap_count", Value::Int(10)).unwrap();
        let ev_low: EvalScore = eval_settings(&table, &low);
        assert_eq!(ev_low.raw_heat, -12);
        assert_eq!(ev_low.heat, 0);
        assert_eq!(ev_low.raw_entropy, -6);
        assert_eq!(ev_low.entropy, 0);
        assert_eq!(ev_low.entropy_categories, [0, 0, 0, -6, 0]);

        let mut high: Settings = Settings::default();
        high.set("enemy_health", Value::Int(500)).unwrap();
        high.set("no_heart_drops", Value::Bool(true)).unwrap();
        let ev_high: EvalScore = eval_settings(&table, &high);
        assert_eq!(ev_high.raw_heat, 120);
        assert_eq!(ev_high.heat, 100);
        assert_eq!(ev_high.raw_entropy, 110);
        assert_eq!(ev_high.entropy, 100);
        assert_eq!(ev_high.entropy_categories, [110, 0, 0, 0, 0]);
    }

    #[test]
    fn save_rejects_none_data_dir_and_bad_extra_keys() {
        let empty_ok: Json = Json::obj().with("version", Json::Int(1)).with("settings", Json::obj());
        assert_eq!(save_from(None, None, &empty_ok, default_write_rename).unwrap_err().status, 404);
        let dir: TempDir = TempDir::new("extra-keys");
        let extra_top: Json = Json::obj()
            .with("version", Json::Int(1))
            .with("settings", Json::obj())
            .with("extra", Json::Bool(true));
        assert_eq!(save_from(Some(dir.path()), None, &extra_top, default_write_rename).unwrap_err().status, 400);

        let wrapped: Json = Json::obj().with(
            "weights",
            Json::obj().with("version", Json::Int(1)).with("settings", Json::obj()),
        );
        let res: Json = save_from(Some(dir.path()), None, &wrapped, default_write_rename).unwrap();
        assert_eq!(res.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(res.get("settings_count"), Some(&Json::Int(0)));
    }

    #[test]
    fn load_handles_missing_file_and_none_data_dir_without_error() {
        let dir: TempDir = TempDir::new("missing");
        let res_missing: Json = load_from(Some(dir.path()), None).unwrap();
        assert_eq!(res_missing.get("found"), Some(&Json::Bool(false)));
        assert_eq!(res_missing.get("version"), Some(&Json::Int(1)));
        assert_eq!(res_missing.get("settings_count"), Some(&Json::Int(0)));
        assert_eq!(
            res_missing.get("weights").and_then(|w| w.get("settings")).and_then(Json::as_obj),
            Some(&[][..])
        );
        let err_str: &str = res_missing.get("error").and_then(Json::as_str).unwrap();
        assert!(err_str.contains(WEIGHTS_FILE), "{err_str}");
        assert!(err_str.contains("switch Data Folder in Settings or save to create it"), "{err_str}");
        assert!(res_missing.get("catalog").and_then(Json::as_arr).is_some_and(|a| !a.is_empty()));
        assert_eq!(res_missing.get("categories").and_then(Json::as_arr).map(|a| a.len()), Some(7));
        assert!(res_missing.get("presets").and_then(|p| p.get("default")).is_some());
        assert!(res_missing.get("summary").and_then(|s| s.get("default")).is_some());

        let res_none: Json = load_from(None, None).unwrap();
        assert_eq!(res_none.get("found"), Some(&Json::Bool(false)));
        assert_eq!(res_none.get("weights_path"), Some(&Json::Str(String::new())));
    }

    #[test]
    fn load_rejects_corrupt_or_invalid_existing_file_with_422() {
        let dir: TempDir = TempDir::new("corrupt");
        let p: PB = dir.path().join(WEIGHTS_FILE);
        fs::write(&p, "{bad json").unwrap();
        let err_json: Fail = load_from(Some(dir.path()), None).unwrap_err();
        assert_eq!(err_json.status, 422);

        fs::write(&p, "{\"version\": 2, \"settings\": {}}\n").unwrap();
        let err_ver: Fail = load_from(Some(dir.path()), None).unwrap_err();
        assert_eq!(err_ver.status, 422);
    }

    #[test]
    fn validation_rejects_bad_category_duplicate_knots_and_non_int_weights_with_400() {
        let dir: TempDir = TempDir::new("validate");

        let bad_cat: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "open_forest",
                Json::obj().with("category", "bogus".into()).with("options", Json::obj()),
            ),
        );
        assert_eq!(validate_weights(&bad_cat).unwrap_err().status, 400);
        assert_eq!(save_from(Some(dir.path()), None, &bad_cat, default_write_rename).unwrap_err().status, 400);

        let dup_knot: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "enemy_health",
                Json::obj().with("category", "heat".into()).with(
                    "knots",
                    Json::Arr(vec![
                        Json::obj().with("value", Json::Int(100)).with("entropy", Json::Int(0)).with("heat", Json::Int(0)),
                        Json::obj().with("value", Json::Int(100)).with("entropy", Json::Int(0)).with("heat", Json::Int(5)),
                    ]),
                ),
            ),
        );
        assert_eq!(validate_weights(&dup_knot).unwrap_err().status, 400);
        assert_eq!(save_from(Some(dir.path()), None, &dup_knot, default_write_rename).unwrap_err().status, 400);

        let empty_knots: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "enemy_health",
                Json::obj().with("category", "heat".into()).with("knots", Json::Arr(Vec::new())),
            ),
        );
        assert_eq!(validate_weights(&empty_knots).unwrap_err().status, 400);

        let float_weight: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "no_heart_drops",
                Json::obj().with("category", "heat".into()).with(
                    "options",
                    Json::obj().with(
                        "true",
                        Json::obj().with("entropy", Json::Num(1.5)).with("heat", Json::Int(3)),
                    ),
                ),
            ),
        );
        assert_eq!(validate_weights(&float_weight).unwrap_err().status, 400);
        assert_eq!(save_from(Some(dir.path()), None, &float_weight, default_write_rename).unwrap_err().status, 400);

        let bad_per_item: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "starting_items",
                Json::obj()
                    .with("category", "gating".into())
                    .with("options", Json::obj())
                    .with("per_item", Json::obj().with("entropy", "nope".into()).with("heat", Json::Int(0))),
            ),
        );
        assert_eq!(validate_weights(&bad_per_item).unwrap_err().status, 400);
        assert!(!dir.path().join(WEIGHTS_FILE).exists());
    }

    #[test]
    fn save_preserves_unknown_keys_sorts_knots_and_formats_cleanly() {
        let dir: TempDir = TempDir::new("preserve");
        let p: PB = dir.path().join(WEIGHTS_FILE);
        let initial: &str = concat!(
            "{\n",
            "  \"version\": 1,\n",
            "  \"settings\": {\n",
            "    \"heat_mode\": {\n",
            "      \"category\": \"none\",\n",
            "      \"options\": {\n",
            "        \"off\": {\n",
            "          \"entropy\": 0,\n",
            "          \"heat\": 0\n",
            "        },\n",
            "        \"hud\": {\n",
            "          \"entropy\": 0,\n",
            "          \"heat\": 0\n",
            "        }\n",
            "      }\n",
            "    }\n",
            "  }\n",
            "}\n"
        );
        fs::write(&p, initial).unwrap();

        let body: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj()
                .with(
                    "shuffle_pots",
                    Json::obj().with("category", "pool".into()).with(
                        "options",
                        Json::obj()
                            .with("all", delta_json(Delta { entropy: 9, heat: 0 }))
                            .with("off", delta_json(Delta { entropy: 0, heat: 0 })),
                    ),
                )
                .with(
                    "enemy_health",
                    Json::obj().with("category", "heat".into()).with(
                        "knots",
                        Json::Arr(vec![
                            Json::obj().with("value", Json::Int(500)).with("entropy", Json::Int(0)).with("heat", Json::Int(9)),
                            Json::obj().with("value", Json::Int(25)).with("entropy", Json::Int(0)).with("heat", Json::Int(-10)),
                            Json::obj().with("value", Json::Int(100)).with("entropy", Json::Int(0)).with("heat", Json::Int(0)),
                        ]),
                    ),
                ),
        );

        let res: Json = save_from(Some(dir.path()), None, &body, default_write_rename).unwrap();
        assert_eq!(res.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(res.get("version"), Some(&Json::Int(1)));
        assert_eq!(res.get("settings_count"), Some(&Json::Int(3)));
        assert!(res.get("summary").and_then(|s| s.get("default")).is_some());

        let saved_text: String = fs::read_to_string(&p).unwrap();
        assert!(!saved_text.contains("\r\n"));
        assert!(saved_text.ends_with('\n'));
        assert!(!p.with_extension("json.tmp").exists());

        let parsed: Json = json::parse_with(&saved_text, &BIG).unwrap();
        let keys: Vec<&str> = parsed.get("settings").and_then(Json::as_obj).unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, vec!["enemy_health", "heat_mode", "shuffle_pots"]);

        let knots: &[Json] = parsed
            .get("settings")
            .and_then(|s| s.get("enemy_health"))
            .and_then(|e| e.get("knots"))
            .and_then(Json::as_arr)
            .unwrap();
        let knot_vals: Vec<i64> = knots.iter().filter_map(|k| k.get("value").and_then(Json::as_i64)).collect();
        assert_eq!(knot_vals, vec![25, 100, 500]);

        let pots_opts: Vec<&str> = parsed
            .get("settings")
            .and_then(|s| s.get("shuffle_pots"))
            .and_then(|e| e.get("options"))
            .and_then(Json::as_obj)
            .unwrap()
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(pots_opts, vec!["off", "all"]);

        let loaded: Json = load_from(Some(dir.path()), None).unwrap();
        assert_eq!(loaded.get("found"), Some(&Json::Bool(true)));
        assert_eq!(loaded.get("error"), Some(&Json::Null));
        assert_eq!(loaded.get("settings_count"), Some(&Json::Int(3)));
    }

    #[test]
    fn save_with_cleans_up_tmp_file_on_rename_failure() {
        let dir: TempDir = TempDir::new("tmp-cleanup");
        let p: PB = dir.path().join(WEIGHTS_FILE);
        let tmp_p: PB = p.with_extension("json.tmp");
        let orig: &str = "{\n  \"version\": 1,\n  \"settings\": {}\n}\n";
        fs::write(&p, orig).unwrap();

        let body: Json = Json::obj().with("version", Json::Int(1)).with(
            "settings",
            Json::obj().with(
                "no_heart_drops",
                Json::obj().with("category", "heat".into()).with(
                    "options",
                    Json::obj()
                        .with("false", delta_json(Delta { entropy: 0, heat: 0 }))
                        .with("true", delta_json(Delta { entropy: 0, heat: 3 })),
                ),
            ),
        );

        let err: Fail = save_from(Some(dir.path()), None, &body, |tmp, _dst, text| {
            assert_eq!(tmp, tmp_p);
            fs::write(tmp, text.as_bytes()).unwrap();
            assert!(tmp.exists());
            Err(Fail::new(500, "injected rename failure"))
        })
        .unwrap_err();
        assert_eq!(err.status, 500);
        assert!(!tmp_p.exists());
        assert_eq!(fs::read_to_string(&p).unwrap(), orig);
    }

    #[test]
    fn a_weights_save_waits_for_the_data_lock() {
        let dir: TempDir = TempDir::new("lock");
        let d: PB = dir.path().to_path_buf();
        let body: Json = Json::obj().with("version", Json::Int(1)).with("settings", Json::obj());
        crate::data_lock::waits(move || save_from(Some(&d), None, &body, default_write_rename)).unwrap();
        assert!(dir.path().join(WEIGHTS_FILE).is_file());
    }
}
