use std::collections::BTreeSet as BS;

use crate::error::{Error as E, Res};
use crate::json::Json;
use crate::logic_items::ItemId;
use crate::logic_val::Val;
use crate::rule_ast::{Bop, Cmp};
use crate::rules::{Node, Rule};
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::slice::generate::{allowed, prepare, Prep};
use crate::slice::pick::scoped;
use crate::slice::support::{Plan, Songs};
use crate::rng::Rng;
use crate::search::{explore, Search};
use crate::world::{LocId, Placement, World};

pub const FORMAT: &str = "ootrr-ap-bundle";
pub const VERSION: i64 = 1;
pub const GAME: &str = "OOTRR";
pub const SEED: &str = "archipelago";
/// The app version a bundle comes from. A room needs the same one to build its mods.
pub const APP: &str = env!("CARGO_PKG_VERSION");

fn int(n: usize) -> Json {
    Json::Int(n as i64)
}

fn ids(v: &[ItemId]) -> Json {
    Json::Arr(v.iter().map(|i| int(*i)).collect())
}

fn val(v: &Val) -> Json {
    match v {
        Val::Bool(b) => Json::Bool(*b),
        Val::Int(n) => Json::Int(*n),
        Val::Float(f) => Json::Num(*f),
        Val::Str(s) => Json::Str(s.clone()),
        Val::List(l) => Json::Arr(l.iter().map(val).collect()),
        Val::Map(m) => Json::Obj(m.iter().map(|(k, x)| (k.clone(), val(x))).collect()),
    }
}

fn tag(t: &str, rest: Vec<Json>) -> Json {
    let mut v: Vec<Json> = vec![Json::Str(t.to_string())];
    v.extend(rest);
    Json::Arr(v)
}

fn cmp(c: Cmp) -> &'static str {
    match c {
        Cmp::Eq => "==",
        Cmp::Ne => "!=",
        Cmp::Lt => "<",
        Cmp::Le => "<=",
        Cmp::Gt => ">",
        Cmp::Ge => ">=",
        Cmp::In => "in",
        Cmp::NotIn => "not in",
    }
}

fn bop(b: Bop) -> &'static str {
    match b {
        Bop::Add => "+",
        Bop::Sub => "-",
        Bop::Mul => "*",
        Bop::Div => "/",
        Bop::Floor => "//",
        Bop::Rem => "%",
    }
}

pub fn node(n: &Node) -> Json {
    match n {
        Node::Const(v) => tag("c", vec![val(v)]),
        Node::Has(i, k) => tag("h", vec![int(*i), Json::Int(*k as i64)]),
        Node::Any(v) => tag("any", vec![ids(v)]),
        Node::All(v) => tag("all", vec![ids(v)]),
        Node::Item(i) => tag("i", vec![int(*i)]),
        Node::Distinct(v) => tag("d", vec![ids(v)]),
        Node::Age => tag("age", vec![]),
        Node::AgeIs(a) => tag("ageis", vec![Json::Str(a.name().to_string())]),
        Node::Tod(f, skip) => tag("tod", vec![Json::Int(*f as i64), node(skip)]),
        Node::Not(x) => tag("not", vec![node(x)]),
        Node::Neg(x) => tag("neg", vec![node(x)]),
        Node::And(v) => tag("and", vec![Json::Arr(v.iter().map(node).collect())]),
        Node::Or(v) => tag("or", vec![Json::Arr(v.iter().map(node).collect())]),
        Node::Cmp(c, a, b) => tag("cmp", vec![Json::Str(cmp(*c).to_string()), node(a), node(b)]),
        Node::Bin(o, a, b) => tag("bin", vec![Json::Str(bop(*o).to_string()), node(a), node(b)]),
        Node::If(k, t, e) => tag("if", vec![node(k), node(t), node(e)]),
        Node::List(v) => tag("list", vec![Json::Arr(v.iter().map(node).collect())]),
    }
}

fn rule(r: &Rule) -> Json {
    if r.always {
        return Json::Bool(true);
    }
    if r.never {
        return Json::Bool(false);
    }
    node(&r.node)
}

fn opt(s: &Option<String>) -> Json {
    match s {
        Some(x) => Json::Str(x.clone()),
        None => Json::Null,
    }
}

pub fn world_json(w: &World) -> Json {
    let items: Vec<Json> = (0..w.items.len())
        .map(|i| Json::obj().with("name", Json::Str(w.items.names[i].clone())).with("adv", Json::Bool(w.items.adv[i])).with("event", Json::Bool(w.items.event[i])))
        .collect();
    let regions: Vec<Json> = w
        .regions
        .iter()
        .map(|r| {
            Json::obj()
                .with("name", Json::Str(r.name.clone()))
                .with("time", Json::Int(r.provides_time as i64))
                .with("dungeon", opt(&r.dungeon))
                .with("scene", opt(&r.scene))
                .with("exits", Json::Arr(r.exits.iter().map(|x| int(*x)).collect()))
                .with("locs", Json::Arr(r.locations.iter().map(|x| int(*x)).collect()))
        })
        .collect();
    let exits: Vec<Json> = w.exits.iter().map(|x| Json::obj().with("name", Json::Str(x.name.clone())).with("from", int(x.from)).with("to", int(x.to)).with("rule", rule(&x.rule))).collect();
    let locs: Vec<Json> = w
        .locs
        .iter()
        .map(|l| {
            Json::obj()
                .with("name", Json::Str(l.name.clone()))
                .with("region", int(l.region))
                .with("rule", rule(&l.rule))
                .with("event", l.event.map(int).unwrap_or(Json::Null))
        })
        .collect();
    let tod: BS<u32> = w.tod_users.iter().copied().collect();
    Json::obj()
        .with("items", Json::Arr(items))
        .with("regions", Json::Arr(regions))
        .with("exits", Json::Arr(exits))
        .with("locs", Json::Arr(locs))
        .with("goal", rule(&w.goal))
        .with("start", Json::Arr(w.start.iter().map(|(i, n)| Json::Arr(vec![int(*i), Json::Int(*n as i64)])).collect()))
        .with("root", int(w.root))
        .with("real", Json::Arr(w.real.iter().map(|l| int(*l)).collect()))
        .with("tod_users", Json::Arr(tod.iter().map(|s| Json::Int(*s as i64)).collect()))
}

/// Where a dungeon item may go, by its kind's setting.
fn keep(p: &Plan, kind: &str) -> Option<crate::slice::support::Keep> {
    match kind {
        "SmallKey" => Some(p.keys.small),
        k => crate::slice::dungeon_items::keep_of(p, k),
    }
}

/// True for an item that stays in its own world. A dungeon item may go to other worlds only when
/// its setting is Anywhere and the mailbox can hand it over (crate::ap::mailbox::dungeon_item).
fn local_only(d: &Data, p: &Plan, name: &str) -> bool {
    let Some(i) = d.item(name) else { return false };
    // A boss soul goes anywhere: the mailbox hands one over (crate::ap::mailbox::soul).
    if crate::boss_souls::is_item(name) {
        return super::mailbox::soul(name).is_none();
    }
    if crate::slice::silver::is_item(name) || crate::enemy_souls::is_item(name) {
        return true;
    }
    if super::mailbox::LOCAL_KINDS.contains(&i.kind.as_str()) {
        return !(keep(p, &i.kind) == Some(crate::slice::support::Keep::Anywhere) && super::mailbox::dungeon_item(d, name).is_some());
    }
    if scoped(p, &i.kind) || crate::slice::dungeon_items::handles(p, &i.kind) {
        return true;
    }
    if p.keys_roam() && i.kind == "SmallKey" {
        return true;
    }
    // With End of dungeons, only the bosses and Rauru take them, and nothing else fits there.
    if p.rewards.dungeon_own && i.kind == "DungeonReward" {
        return true;
    }
    p.songs == Songs::Own && i.actor.as_deref().is_some_and(crate::slice::generate::is_song)
}

const TARGETS: &str = include_str!("../../../../data/tracker_targets.json");
pub const CHEST_FLAG: &str = "IsTreasureBoxOpen.";
/// Set by the Gold Skulltula itself when it is killed (Enemy_Skulltula_Gold's Disappear action),
/// before its item is picked up, so it does not tell whether its check is done. Its two saved
/// rows are written by the pickup once its get ends (OneShotGoldTokenDeadAfter).
pub const SKULL_FLAG: &str = "IsGoldSkullDead.";
/// Set whenever an item's get plays, wherever it came from, so it tells nothing about one
/// location once items are shuffled (a received Song of Time set Song from Ocarina of Time's).
pub const ITEM_GET_FLAG: &str = "HavePlayedGetEvent.";
/// Set by the Gerudo jail key actors themselves (Obj_Dungeon_SmallKey_GerudoFortress_01 to 04):
/// the hideout's logic graphs only read them. A jail spot holding another item never sets it.
pub const JAIL_KEY_FLAG: &str = "IsGet_SmallKey_GerudoFortress.";

/// False for a flag that cannot tell whether one location was collected: one that belongs to an
/// item rather than a place, or that is set before the item is picked up.
pub fn location_flag(f: &str) -> bool {
    !f.starts_with(ITEM_GET_FLAG) && !f.starts_with(JAIL_KEY_FLAG) && !f.starts_with(SKULL_FLAG)
}

pub struct Detect {
    by: std::collections::HashMap<String, Vec<Json>>,
}

impl Detect {
    pub fn load() -> Res<Detect> {
        let j: Json = crate::json::parse(TARGETS)?;
        let mut by: std::collections::HashMap<String, Vec<Json>> = std::collections::HashMap::new();
        for t in j.get("targets").and_then(|v| v.as_arr()).unwrap_or(&[]) {
            if let Some(n) = t.get("ootr").and_then(|v| v.as_str()) {
                by.entry(n.to_string()).or_default().push(t.clone());
            }
        }
        Ok(Detect { by })
    }

    /// Flags and keys that more than one location would claim. The client counts a location as
    /// found when any of its flags or keys is set, so a shared one would send every location
    /// that names it. Every location the catalog or the tracker knows is counted, shuffled or
    /// not, because an unshuffled one still sets its flag or key.
    pub fn shared(&self, d: &Data) -> Res<BS<String>> {
        let mut names: BS<&str> = d.cat.locs.iter().chain(&d.pots.locs).map(|l| l.name.as_str()).collect();
        names.extend(self.by.keys().map(|k| k.as_str()));
        let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for n in names {
            let (f, k): (BS<String>, BS<String>) = self.of(d, n)?;
            for x in f.into_iter().chain(k) {
                *seen.entry(x).or_default() += 1;
            }
        }
        Ok(seen.into_iter().filter(|(_, c)| *c > 1).map(|(x, _)| x).collect())
    }

    /// True when nothing of the game shows this check, and the build can mark it itself.
    pub fn needs_mark(&self, d: &Data, shared: &BS<String>, name: &str) -> Res<bool> {
        let (f, k): (BS<String>, BS<String>) = self.of(d, name)?;
        Ok(f.iter().chain(&k).all(|x| shared.contains(x)) && super::checks::markable(d, name))
    }

    pub fn of(&self, d: &Data, name: &str) -> Res<(BS<String>, BS<String>)> {
        let mut flags: BS<String> = BS::new();
        let mut keys: BS<String> = BS::new();
        if let Some(l) = d.pots.get(name) {
            // Its own row is set when it breaks, which is the check where it holds the item itself.
            // Where the build made a gold twin, the check is the row of the pickup the twin
            // reveals, which is set when the item is taken.
            return Ok((flags, l.refs.iter().flat_map(|r| [r.hash, crate::pot_slice::twin::pick_hash(r.hash)]).map(|h| h.to_string()).collect()));
        }
        if crate::enemy_insanity::check::is_check(name) {
            return Ok((crate::enemy_insanity::check::flags(name)?, keys));
        }
        if let Some(s) = crate::shops::table().ok().and_then(|t| t.slot(name)) {
            // How often each keeper sold the slot: 0 or 1, as a deal sells once.
            flags.extend(s.counters.iter().cloned());
        } else if crate::slice::skulls::is_skull(d, name) {
            for h in crate::slice::skull_names::hashes(d, name) {
                keys.insert(h.to_string());
            }
        } else if let Some(c) = d.cat.by_name(name) {
            for r in &c.refs {
                if c.kind == "chest" {
                    flags.insert(format!("{CHEST_FLAG}{}", r.hash));
                } else {
                    keys.insert(r.hash.to_string());
                }
            }
        }
        let breakable = |k: &String| d.pots.locs.iter().any(|l| l.refs.iter().any(|r| r.hash.to_string() == *k));
        let strs = |t: &Json, k: &str| -> Vec<String> { t.get(k).and_then(|v| v.as_arr()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default() };
        for t in self.by.get(name).map(|v| v.as_slice()).unwrap_or(&[]) {
            match t.get("how").and_then(|v| v.as_str()) {
                Some("flag") if !t.get("weak").and_then(|v| v.as_bool()).unwrap_or(false) => flags.extend(strs(t, "flags").into_iter().filter(|f| location_flag(f))),
                Some("key") => keys.extend(strs(t, "keys").into_iter().chain(strs(t, "keys2")).filter(|k| !breakable(k))),
                _ => {}
            }
        }
        Ok((flags, keys))
    }
}

/// True where the mod can hold another player's item: a chest, an NPC or scene gift, a shop deal,
/// and a pickup on the ground, in a breakable or at a Gold Skulltula (crate::ap::pickup).
pub fn foreign_ok(d: &Data, name: &str) -> bool {
    crate::shops::is_loc(name) || d.cat.by_name(name).is_some_and(|c| c.kind == "chest" || crate::slice::pickups::on_ground(c)) || d.flow.by_name(name).is_some() || d.pots.has(name) || crate::slice::skulls::is_skull(d, name)
}

fn kind_of(d: &Data, name: &str) -> String {
    if let Some(c) = d.cat.by_name(name).or_else(|| d.pots.get(name)) {
        return c.kind.clone();
    }
    if d.flow.by_name(name).is_some() {
        return "npc".to_string();
    }
    if crate::shops::is_loc(name) {
        return "shop".to_string();
    }
    if crate::enemy_insanity::check::is_check(name) {
        return "enemy".to_string();
    }
    "other".to_string()
}

pub fn export(d0: &Data, s: &Settings, preset: &str) -> Res<Json> {
    Ok(export_with(d0, s, preset, SEED, 0)?.0)
}

/// Another name players look an item up by: "Progressive Bomb Bag" for the Bomb Bag, which is the
/// next bag each time, and "Hookshot" for the Progressive Hookshot.
fn alias(d: &Data, item: &str) -> Option<String> {
    match item.strip_prefix("Progressive ") {
        Some(rest) => Some(rest.to_string()),
        None => d.family(item).map(|_| format!("Progressive {item}")),
    }
}

const GROUPS: [(&str, &[&str]); 5] = [
    ("Small Keys", &["SmallKey", "HideoutSmallKey"]),
    ("Boss Keys", &["BossKey", "GanonBossKey"]),
    ("Maps", &["Map"]),
    ("Compasses", &["Compass"]),
    ("Dungeon Rewards", &["DungeonReward"]),
];

fn groups(d: &Data, items: &BS<String>) -> Json {
    let mut out: Json = Json::obj();
    let mut put = |name: &str, pick: &dyn Fn(&crate::slice::data::Item) -> bool| {
        let v: Vec<&str> = items.iter().filter(|n| d.item(n).is_some_and(pick)).map(|s| s.as_str()).collect();
        if !v.is_empty() {
            out.put(name, Json::strs(v.into_iter()));
        }
    };
    for (name, kinds) in GROUPS {
        put(name, &|i| kinds.contains(&i.kind.as_str()));
    }
    put("Songs", &|i| i.actor.as_deref().is_some_and(crate::slice::generate::is_song));
    put("Bottles", &|i| i.name.starts_with("Bottle"));
    put("Progressive Items", &|i| d.family(&i.name).is_some());
    put("Rupees", &|i| i.actor.as_deref().is_some_and(|a| super::mailbox::RUPEES.iter().any(|r| r.0 == a)));
    out
}

pub fn names(d: &Data) -> Res<Json> {
    let mut over: Vec<(&str, &str)> = crate::spots::FULL.to_vec();
    over.push((crate::flow_extra::potion::KEY, crate::flow_extra::potion::ON));
    over.push((crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON));
    over.push((crate::slice::skull_rules::KEY, crate::slice::skull_rules::ON));
    let w: World = crate::slice::logic::world_with(d, &over)?;
    let mut locs: BS<String> = w.real.iter().map(|l| w.locs[*l].name.clone()).collect();
    locs.extend(crate::shops::data::table()?.names.iter().cloned());
    locs.extend(crate::enemy_rando::data::data()?.placements.iter().filter_map(|p| p.drop.clone()));
    // Only what a pool can hold: the logic's events and helper rules are items of its world too.
    let records: std::collections::BTreeMap<&str, super::mailbox::Record> = d.items.iter().filter_map(|i| super::mailbox::Record::of(d, "000000000000", &i.name).ok().map(|r| (i.name.as_str(), r))).collect();
    let own = |i: &crate::slice::data::Item| super::mailbox::LOCAL_KINDS.contains(&i.kind.as_str()) || crate::slice::silver::is_item(&i.name) || crate::boss_souls::is_item(&i.name) || crate::enemy_souls::is_item(&i.name);
    let items: BS<String> = d.items.iter().filter(|i| records.contains_key(i.name.as_str()) || own(i)).map(|i| i.name.clone()).collect();
    let mut aliases: Json = Json::obj();
    for n in &items {
        if let Some(a) = alias(d, n).filter(|a| !items.contains(a)) {
            aliases.put(&a, Json::Str(n.clone()));
        }
    }
    Ok(Json::obj()
        .with("give", Json::strs(records.keys().copied()))
        .with("quiet", Json::strs(records.iter().filter(|(_, r)| r.quiet()).map(|(n, _)| *n)))
        .with("groups", groups(d, &items))
        .with("aliases", aliases)
        .with("format", Json::Str("ootrr-ap-names".to_string()))
        .with("version", Json::Int(VERSION))
        .with("locations", Json::strs(locs.iter().map(|x| x.as_str())))
        .with("items", Json::strs(items.iter().map(|x| x.as_str()))))
}

fn roll_value(rng: &mut Rng, s: &crate::settings::model::Setting) -> Option<crate::settings::model::Value> {
    use crate::settings::model::{Kind, Value};
    match s.kind {
        Kind::Toggle => Some(Value::Bool(rng.below(2) == 1)),
        Kind::Choice if !s.choices.is_empty() => Some(Value::s(&s.choices[rng.below(s.choices.len() as u64) as usize].id)),
        Kind::Number if s.max >= s.min => {
            let step: i64 = s.step.max(1);
            let n: i64 = (s.max - s.min) / step;
            Some(Value::Int(s.min + step * rng.below(n as u64 + 1) as i64))
        }
        Kind::Multi if !s.choices.is_empty() => Some(Value::Set(s.choices.iter().filter(|_| rng.below(2) == 1).map(|c| c.id.clone()).collect())),
        _ => None,
    }
}

pub fn roll(rng: &mut Rng, base: &Settings, k: usize) -> Option<Settings> {
    let all: Vec<&crate::settings::model::Setting> = crate::settings::schema().settings.iter().filter(|s| !s.legacy).collect();
    let mut s: Settings = base.clone();
    for _ in 0..k {
        let one = all[rng.below(all.len() as u64) as usize];
        if let Some(v) = roll_value(rng, one) {
            let _ = s.set(&one.id, v);
        }
    }
    s.finish().ok()
}

fn probes(w: &World, free: &[LocId], fixed: &Placement, pool: &[ItemId], n: usize) -> Json {
    let mut rng: Rng = Rng::from_text("ootrr archipelago probes");
    let mut out: Vec<Json> = Vec::with_capacity(n);
    for k in 0..n {
        let keep: u64 = if k + 1 == n { 100 } else { (k as u64 * 100) / n.max(1) as u64 };
        let held: Vec<ItemId> = pool.iter().copied().filter(|_| rng.below(100) < keep).collect();
        let s: Search = explore(w, fixed, &held);
        let reach: Vec<Json> = free.iter().filter(|l| s.loc_access(**l)).map(|l| int(*l)).collect();
        out.push(Json::obj().with("held", ids(&held)).with("reach", Json::Arr(reach)).with("won", Json::Bool(s.won())));
    }
    Json::Arr(out)
}

pub fn export_with(d0: &Data, given: &Settings, preset: &str, seed: &str, n: usize) -> Res<(Json, Json)> {
    // A random starting age is rolled from the seed here and again by the build (ap::patch::check).
    let aged: Settings = crate::start_age::settle(given, seed)?;
    let s: &Settings = &aged;
    if crate::ganon_trials::unsettled(s) {
        return Err(E::Msg(crate::ganon_trials::NO_AP.to_string()));
    }
    let Prep { p, lay: _, owned, w, vanilla, pk, gates: _, bosses: _, grottos, spawn: _, base } = prepare(d0, s, seed, &[])?;
    if grottos.is_some() {
        return Err(E::Msg(crate::grotto_shuffle::NO_AP.to_string()));
    }
    if crate::start_age::needs_door(p.age, &p.door) && !crate::start_age::crosses(&w, &base, &pk.free)? {
        return Err(E::Msg(crate::start_age::stuck(&p.door).to_string()));
    }
    // Another world cannot send a Triforce Piece yet: it has no mailbox record.
    if p.triforce.is_some() {
        return Err(E::Msg("archipelago: Triforce Hunt is not supported yet, turn it off for an Archipelago world".to_string()));
    }
    if p.rings.on() {
        return Err(E::Msg("archipelago: Keyrings are not supported yet, set Keyrings to Off for an Archipelago world".to_string()));
    }
    let d: &Data = owned.as_ref().unwrap_or(d0);
    let warnings: Vec<String> = Vec::new();
    let lacs: Vec<(LocId, ItemId)> = crate::lacs_key::forced(&w, &p, &pk.free, &base, &[])?;
    let free: Vec<LocId> = pk.free.clone();
    let mut pool: Vec<ItemId> = Vec::with_capacity(free.len());
    for l in &free {
        pool.push(base.get(*l).ok_or_else(|| E::Msg(format!("archipelago: the shuffled location {} holds no pool item", w.locs[*l].name)))?);
    }
    let kinds: BS<ItemId> = pool.iter().copied().collect();
    let kinds: Vec<ItemId> = kinds.into_iter().collect();
    let mut rows: Vec<Json> = Vec::with_capacity(free.len());
    let mut loose: usize = 0;
    let det: Detect = Detect::load()?;
    let shared: BS<String> = det.shared(d)?;
    let placed: std::collections::BTreeMap<String, String> = free.iter().map(|l| (w.locs[*l].name.clone(), String::new())).collect();
    let mut blind: Vec<String> = Vec::new();
    // A spot that takes only songs or only dungeon rewards takes no other player's item either. A
    // shop can leave rupees out and still sell every other item.
    let plain: Option<ItemId> = w.item("Rupees (5)");
    for l in &free {
        let name: &str = &w.locs[*l].name;
        let fixed = |i: ItemId| {
            let item: &str = &w.items.names[i];
            d.family(item).is_some_and(|f| crate::slice::tier_order::give_of(d, &placed, name, item, f) != crate::slice::tier_order::Give::Flow)
        };
        let deny: Vec<ItemId> = kinds
            .iter()
            .copied()
            .filter(|i| !allowed(d, &w, &p, *i, *l) || crate::progression_places::refuses(d, &p, name, &w.items.names[*i]) || fixed(*i))
            .collect();
        if deny.is_empty() {
            loose += 1;
        }
        let here: Option<&String> = w.regions[w.locs[*l].region].dungeon.as_ref();
        let (mut flags, mut keys): (BS<String>, BS<String>) = det.of(d, name)?;
        flags.retain(|x| !shared.contains(x));
        keys.retain(|x| !shared.contains(x));
        if det.needs_mark(d, &shared, name)? {
            flags.insert(super::checks::flag(name));
        }
        if flags.is_empty() && keys.is_empty() {
            blind.push(name.to_string());
        }
        rows.push(
            Json::obj()
                .with("loc", int(*l))
                .with("kind", Json::Str(kind_of(d, name)))
                .with("dungeon", opt(&here.cloned()))
                .with("vanilla", vanilla.get(*l).map(|i| Json::Str(w.items.names[i].clone())).unwrap_or(Json::Null))
                .with("foreign", Json::Bool(foreign_ok(d, name) && (crate::shops::is_loc(name) || plain.is_none_or(|i| allowed(d, &w, &p, i, *l)))))
                .with("excluded", Json::Bool(p.excluded.iter().any(|e| e == name)))
                .with("noprog", Json::Bool(!p.places.all() && p.places.is_off(d, name)))
                .with("deny", ids(&deny))
                .with("flags", Json::strs(flags.iter().map(|x| x.as_str())))
                .with("keys", Json::strs(keys.iter().map(|x| x.as_str()))),
        );
    }
    let mut fixed_place: Placement = Placement::new(w.locs.len());
    for l in w.real.iter().filter(|l| !free.contains(l)) {
        if let Some(i) = vanilla.get(*l) {
            fixed_place.put(*l, i);
        }
    }
    let checks: Json = probes(&w, &free, &fixed_place, &pool, n);
    let fixed: Vec<Json> = w
        .real
        .iter()
        .filter(|l| !free.contains(l))
        .filter_map(|l| vanilla.get(*l).map(|i| Json::Arr(vec![int(*l), int(i)])))
        .collect();
    let items: Vec<Json> = kinds
        .iter()
        .map(|i| {
            let name: &str = &w.items.names[*i];
            let it = d.item(name);
            Json::obj()
                .with("id", int(*i))
                .with("kind", Json::Str(it.map(|x| x.kind.clone()).unwrap_or_default()))
                .with("dungeon", opt(&it.and_then(|x| x.dungeon.clone())))
                .with("junk", Json::Bool(crate::slice::place_rules::junk(d, name)))
                .with("local", Json::Bool(local_only(d, &p, name)))
        })
        .collect();
    Ok((Json::obj()
        .with("format", Json::Str(FORMAT.to_string()))
        .with("version", Json::Int(VERSION))
        .with("game", Json::Str(GAME.to_string()))
        .with("app", Json::Str(APP.to_string()))
        .with("preset", Json::Str(preset.to_string()))
        .with("settings", Json::Str(given.encode()?))
        .with("seed", Json::Str(seed.to_string()))
        .with("world", world_json(&w))
        .with("free", Json::Arr(rows))
        .with("pool", ids(&pool))
        .with("pool_items", Json::Arr(items))
        .with("fixed", Json::Arr(fixed))
        .with("forced", Json::Arr(lacs.iter().map(|(l, i)| Json::Arr(vec![int(*l), int(*i)])).collect()))
        .with("loose", int(loose))
        .with("blind", Json::strs(blind.iter().map(|x| x.as_str())))
        .with("warnings", Json::strs(warnings.iter().map(|x| x.as_str())))
        .with("notes", Json::strs(p.notes.iter().map(|x| x.as_str()))), checks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::generate::{generate_data, GenOpts};

    fn arr<'a>(j: &'a Json, k: &str) -> &'a [Json] {
        j.get(k).and_then(|v| v.as_arr()).unwrap()
    }

    #[test]
    fn the_default_bundle_matches_what_the_generator_shuffles() {
        let d: Data = Data::load().unwrap();
        let s: Settings = Settings::default();
        let b: Json = export(&d, &s, "default").unwrap();
        let w: &Json = b.get("world").unwrap();
        let locs: &[Json] = arr(w, "locs");
        let names: Vec<String> = arr(&b, "free").iter().map(|r| locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap().to_string()).collect();
        let g = generate_data(&d, &s, SEED, &GenOpts::default()).unwrap();
        let mut want: Vec<String> = g.seed_file.placements.keys().cloned().collect();
        let mut got: Vec<String> = names.clone();
        want.sort();
        got.sort();
        assert_eq!(got, want);
        let items: &[Json] = arr(w, "items");
        let mut pool: Vec<String> = arr(&b, "pool").iter().map(|i| items[i.as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap().to_string()).collect();
        let mut placed: Vec<String> = g.seed_file.placements.values().cloned().collect();
        pool.sort();
        placed.sort();
        assert_eq!(pool, placed);
    }

    fn row<'a>(b: &'a Json, name: &str) -> &'a Json {
        let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
        arr(b, "free").iter().find(|r| locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").and_then(|v| v.as_str()) == Some(name)).unwrap()
    }

    fn local(b: &Json, name: &str) -> bool {
        let items: &[Json] = arr(b.get("world").unwrap(), "items");
        let id: i64 = items.iter().position(|i| i.get("name").and_then(|v| v.as_str()) == Some(name)).unwrap() as i64;
        arr(b, "pool_items").iter().find(|m| m.get("id").and_then(|v| v.as_i64()) == Some(id)).and_then(|m| m.get("local")).and_then(|v| v.as_bool()).unwrap()
    }

    fn preset(id: &str) -> Settings {
        crate::settings::presets::builtin().unwrap().into_iter().find(|p| p.id == id).unwrap().apply(&Settings::default()).unwrap()
    }

    /// A song received from another world set its own song spot's get flag, so the client sent
    /// that spot's check without it being done. Item get flags are not used to see a location.
    #[test]
    fn no_location_is_seen_through_an_item_get_flag() {
        let d: Data = Data::load().unwrap();
        let s: Settings = preset("full_shuffle");
        let b: Json = export(&d, &s, "full_shuffle").unwrap();
        for r in arr(&b, "free") {
            for f in arr(r, "flags") {
                assert!(location_flag(f.as_str().unwrap()), "{f:?}");
            }
        }
        // Malon's egg had only its item's get flag: the mod marks it now.
        assert_eq!(arr(row(&b, "HC Malon Egg"), "flags"), [Json::Str(super::super::checks::flag("HC Malon Egg"))]);
        assert_eq!(row(&b, "KF Midos Top Left Chest").get("flags").and_then(|v| v.as_arr()).map(|v| v.len()), Some(1));
    }

    #[test]
    fn jail_keys_are_not_seen_through_their_own_actor_flag() {
        let d: Data = Data::load().unwrap();
        let det: Detect = Detect::load().unwrap();
        for n in ["Hideout 1 Torch Jail Gerudo Key", "Hideout 4 Torches Jail Gerudo Key"] {
            assert!(det.of(&d, n).unwrap().0.is_empty(), "{n}");
        }
        assert_eq!(det.of(&d, "Bottom of the Well Freestanding Key").unwrap().0.into_iter().collect::<Vec<_>>(), vec!["BottomOfTheWell_Level_Room_03_Get_SmallKey".to_string()]);
    }

    /// The catalog had 24 Gold Skulltulas' hashes swapped in cycles (Fire Temple GS Boulder Maze Bombable Wall
    /// held Scarecrow Top's), so killing one sent another's check. A Skulltula is now seen through
    /// the hash the build uses (crate::slice::skull_names), and every Skulltula keeps its signals.
    #[test]
    fn every_skulltula_is_seen_through_the_hash_the_build_uses() {
        let d: Data = Data::load().unwrap();
        let det: Detect = Detect::load().unwrap();
        let shared: BS<String> = det.shared(&d).unwrap();
        let skulls: Vec<&str> = d.cat.locs.iter().map(|l| l.name.as_str()).filter(|n| crate::slice::skulls::is_skull(&d, n)).collect();
        assert!(skulls.len() >= 90, "{}", skulls.len());
        for n in skulls {
            let want: Vec<String> = crate::slice::skull_names::hashes(&d, n).iter().map(|h| h.to_string()).collect();
            let (f, k): (BS<String>, BS<String>) = det.of(&d, n).unwrap();
            // Killing the Skulltula sent its check before the token was picked up.
            assert!(!f.iter().any(|x| x.starts_with(SKULL_FLAG)), "{n}: {f:?}");
            for h in &want {
                assert!(k.contains(h) && !shared.contains(h), "{n}: {h} missing or shared");
            }
        }
        let (_, k): (BS<String>, BS<String>) = det.of(&d, "Fire Temple GS Boulder Maze Bombable Wall").unwrap();
        assert!(!k.contains("9172014785497046138"), "Boulder Maze still watches Scarecrow Top's hash");
    }

    #[test]
    fn an_enemy_check_is_its_own_kind_and_is_watched_only_through_its_own_flag() {
        let d: Data = Data::load().unwrap();
        let det: Detect = Detect::load().unwrap();
        let names: BS<&str> = crate::enemy_rando::data::data().unwrap().placements.iter().filter_map(|p| p.drop.as_deref()).collect();
        assert!(names.contains("Hyrule Field Enemy 12"));
        for n in names {
            let (f, k): (BS<String>, BS<String>) = det.of(&d, n).unwrap();
            assert!(f.iter().all(|x| x.starts_with(crate::enemy_insanity::check::FLAG_HEAD)) && k.is_empty(), "{n}: {f:?} {k:?}");
            assert_eq!(f, crate::enemy_insanity::check::flags(n).unwrap(), "{n}");
            assert_eq!(kind_of(&d, n), "enemy");
            assert!(!foreign_ok(&d, n));
        }
    }

    /// Breaking one Barinade pot sent its neighbours' checks too: they shared map hashes.
    #[test]
    fn no_two_locations_share_a_flag_or_key() {
        let d: Data = Data::load().unwrap();
        for id in ["default", "full_shuffle"] {
            let b: Json = export(&d, &preset(id), id).unwrap();
            let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
            let mut owner: std::collections::HashMap<String, String> = std::collections::HashMap::new();
            for r in arr(&b, "free") {
                let name: &str = locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap();
                for x in arr(r, "flags").iter().chain(arr(r, "keys")) {
                    let x: String = x.as_str().unwrap().to_string();
                    if let Some(o) = owner.insert(x.clone(), name.to_string()) {
                        panic!("{id}: {o} and {name} both use {x}");
                    }
                }
            }
        }
    }

    /// Pots, crates, rocks and grass that the tracker does not name could not be seen, nor could
    /// the ones it gives a neighbour's key. The tracker watches the keys of every one of them.
    #[test]
    fn every_breakable_is_seen_through_the_hash_its_item_is_placed_at() {
        let d: Data = Data::load().unwrap();
        let det: Detect = Detect::load().unwrap();
        let shared: BS<String> = det.shared(&d).unwrap();
        let t: Json = crate::json::parse(TARGETS).unwrap();
        let watched: BS<&str> = arr(&t, "targets")
            .iter()
            .filter(|x| x.get("how").and_then(|v| v.as_str()) == Some("key"))
            .flat_map(|x| arr(x, "keys"))
            .filter_map(|k| k.as_str())
            .collect();
        assert!(d.pots.locs.len() > 600, "{}", d.pots.locs.len());
        for n in &d.pots.locs {
            let (f, k): (BS<String>, BS<String>) = det.of(&d, &n.name).unwrap();
            let want: BS<String> = n.refs.iter().map(|r| r.hash.to_string()).collect();
            // The item may be the pickup of the gold twin of each copy, so that row is watched as well.
            let both: BS<String> = n.refs.iter().flat_map(|r| [r.hash, crate::pot_slice::twin::pick_hash(r.hash)]).map(|h| h.to_string()).collect();
            assert!(f.is_empty() && k == both && !want.is_empty(), "{}: {f:?} {k:?}", n.name);
            assert!(both.is_disjoint(&shared), "{}", n.name);
            assert!(want.is_disjoint(&shared) && want.iter().all(|h| watched.contains(h.as_str())), "{}: {want:?}", n.name);
        }
    }

    /// Shops, pickups, breakables and Gold Skulltulas held only their own world's items.
    #[test]
    fn every_kind_of_spot_takes_other_players_items() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = preset("full_shuffle");
        for (k, v) in [("shuffle_skulltulas", "all"), ("shuffle_shops", "deals_4"), ("shuffle_rocks", "all"), ("shuffle_grass", "all")] {
            s.set(k, crate::settings::model::Value::s(v)).unwrap();
        }
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
        let blind: Vec<&str> = arr(&b, "blind").iter().filter_map(|x| x.as_str()).collect();
        let mut kinds: BS<&str> = BS::new();
        for r in arr(&b, "free") {
            let n: &str = locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap();
            if super::super::checks::NOT_A_GIVE.contains(&n) {
                continue;
            }
            assert!(r.get("foreign").and_then(|v| v.as_bool()).unwrap() && !blind.contains(&n), "{n}");
            kinds.insert(r.get("kind").unwrap().as_str().unwrap());
        }
        for k in ["chest", "npc", "heart", "freestanding", "bossheart", "gs", "shop", "pot", "crate", "flying_pot", "rock", "grass"] {
            assert!(kinds.contains(k), "{k}: {kinds:?}");
        }
        // A deal is seen through the sold counters of all its keepers, which its sale keeps.
        let kf: &Json = row(&b, "KF Shop Right Side Bottom Left");
        assert_eq!(arr(kf, "flags").len(), 3);
        assert!(arr(kf, "flags").iter().all(|f| f.as_str().unwrap().starts_with("Shop_SoldNum.Npc_Kokiri_001_Shop_")));
    }

    /// With Skip Zelda Meeting, a Bow at Zelda's Letter and a Boss Key at Impa's song were never
    /// sent: a new game gives those checks, so their scene never plays. A check the logic has at
    /// once, without going anywhere, must be one whose flag the new game sets.
    #[test]
    fn every_check_the_logic_has_at_once_is_marked_at_new_game() {
        use crate::settings::model::{Kind, Value};
        let d: Data = Data::load().unwrap();
        let mut cases: Vec<Settings> = ["default", "easy", "keysanity", "full_shuffle", "open_world", "races"].iter().map(|id| preset(id)).collect();
        let mut base: Settings = Settings::default();
        base.set("open_forest", Value::s("open")).unwrap();
        base.set("shuffle_songs", Value::s("anywhere")).unwrap();
        for x in crate::settings::schema().settings.iter().filter(|x| !x.legacy && x.kind == Kind::Toggle && (x.id.contains("skip") || x.id.contains("open"))) {
            let mut s: Settings = base.clone();
            s.set(&x.id, Value::Bool(true)).unwrap();
            cases.extend(s.finish().ok());
        }
        let num = |j: &Json, k: &str| j.get(k).unwrap().as_i64().unwrap();
        let mut most: usize = 0;
        for s in cases {
            let Ok(b) = export(&d, &s, "custom") else { continue };
            let w: &Json = b.get("world").unwrap();
            let name = |list: &str, i: i64| arr(w, list)[i as usize].get("name").unwrap().as_str().unwrap().to_string();
            let root: i64 = num(w, "root");
            let mut near: BS<i64> = [root].into();
            near.extend(arr(w, "exits").iter().filter(|e| num(e, "from") == root && e.get("rule") != Some(&Json::Bool(false))).map(|e| num(e, "to")).filter(|r| name("regions", *r) != "Root Exits"));
            let free: Vec<i64> = arr(&b, "free").iter().map(|r| num(r, "loc")).collect();
            let at_once: BS<String> = free.iter().filter(|l| near.contains(&num(&arr(w, "locs")[**l as usize], "region"))).map(|l| name("locs", *l)).collect();
            let p: Plan = crate::slice::support::plan(&s).unwrap();
            let shuffled: Vec<String> = free.iter().map(|l| name("locs", *l)).collect();
            let marks = super::super::checks::wanted(&d, shuffled.iter().map(|n| n.as_str())).unwrap();
            let set: BS<String> = super::super::checks::given(&p, &marks).into_iter().collect();
            assert_eq!(set, at_once.iter().map(|n| super::super::checks::flag(n)).collect::<BS<String>>(), "{at_once:?}");
            for n in &at_once {
                assert!(arr(row(&b, n), "flags").contains(&Json::Str(super::super::checks::flag(n))), "{n}");
            }
            most = most.max(at_once.len());
        }
        assert_eq!(most, 2, "Zelda's Letter and Impa's song with Skip Zelda Meeting");
    }

    /// Every NPC, song and scene was an own item spot the client could not see.
    #[test]
    fn npc_checks_are_seen_and_hold_other_players_items() {
        let d: Data = Data::load().unwrap();
        for id in ["default", "easy", "keysanity", "full_shuffle", "open_world", "races"] {
            let b: Json = export(&d, &preset(id), id).unwrap();
            let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
            let blind: Vec<&str> = arr(&b, "blind").iter().filter_map(|x| x.as_str()).collect();
            for r in arr(&b, "free").iter().filter(|r| r.get("kind").and_then(|v| v.as_str()) == Some("npc")) {
                let n: &str = locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap();
                assert_eq!(blind.contains(&n), super::super::checks::NOT_A_GIVE.contains(&n), "{id}: {n}");
            }
        }
    }

    /// Dungeon Rewards = End of dungeons: the boss spots take only Stones and Medallions, and the
    /// songs on song spots take only songs, so no other player's item fits there.
    #[test]
    fn spots_for_one_kind_of_item_take_no_other_players_item() {
        let d: Data = Data::load().unwrap();
        let b: Json = export(&d, &preset("races"), "races").unwrap();
        let foreign = |b: &Json, n: &str| row(b, n).get("foreign").and_then(|v| v.as_bool()).unwrap();
        assert!(!foreign(&b, "Queen Gohma"));
        let items: &[Json] = arr(b.get("world").unwrap(), "items");
        let rewards: Vec<bool> = arr(&b, "pool_items")
            .iter()
            .filter(|x| x.get("kind").and_then(|v| v.as_str()) == Some("DungeonReward"))
            .map(|x| x.get("local").and_then(|v| v.as_bool()).unwrap() && items[x.get("id").unwrap().as_i64().unwrap() as usize].get("name").is_some())
            .collect();
        assert_eq!(rewards, [true; 9], "they stay in their own world");
        assert!(foreign(&b, "HC Malon Egg"));
        let mut s: Settings = preset("default");
        s.set("shuffle_songs", crate::settings::model::Value::s("own")).unwrap();
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        assert!(!foreign(&b, "Sheik in Forest"));
        assert!(foreign(&b, "KF Midos Top Left Chest"));
    }

    /// LW Ocarina Memory Game asked for the five ocarina notes, which nothing gives while they are
    /// not shuffled, so no seed could ever need it and Archipelago left it out.
    #[test]
    fn every_shuffled_check_is_reachable_with_every_item() {
        let d: Data = Data::load().unwrap();
        for p in crate::settings::presets::builtin().unwrap() {
            let (b, probes) = export_with(&d, &p.apply(&Settings::default()).unwrap(), &p.id, SEED, 1).unwrap();
            let all: &Json = probes.as_arr().unwrap().last().unwrap();
            let reach: BS<i64> = arr(all, "reach").iter().filter_map(|x| x.as_i64()).collect();
            let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
            let dead: Vec<&str> = arr(&b, "free")
                .iter()
                .filter_map(|r| r.get("loc").and_then(|v| v.as_i64()))
                .filter(|l| !reach.contains(l))
                .filter_map(|l| locs[l as usize].get("name").and_then(|v| v.as_str()))
                .collect();
            assert_eq!(dead, Vec::<&str>::new(), "{}", p.id);
        }
    }

    #[test]
    fn the_names_hold_only_items_a_pool_can_hold() {
        let d: Data = Data::load().unwrap();
        let n: Json = names(&d).unwrap();
        let list = |k: &str| -> BS<&str> { arr(&n, k).iter().filter_map(|x| x.as_str()).collect() };
        let (items, give, quiet) = (list("items"), list("give"), list("quiet"));
        for x in ["Epona", "Triforce", "Defeat Queen Gohma", "Deku Tree Lobby Subrule 1"] {
            assert!(!items.contains(x), "{x}");
        }
        assert!(items.contains("Silver Rupee (Ice Cavern Push Block)") && !give.contains("Silver Rupee (Ice Cavern Push Block)"));
        assert!(give.is_subset(&items) && quiet.is_subset(&give));
        assert!(quiet.contains("Rupees (20)") && !quiet.contains("Boomerang"));
        let aliases: &Json = n.get("aliases").unwrap();
        assert_eq!(aliases.get("Progressive Bomb Bag").and_then(|v| v.as_str()), Some("Bomb Bag"));
        assert_eq!(aliases.get("Hookshot").and_then(|v| v.as_str()), Some("Progressive Hookshot"));
        for (g, v) in n.get("groups").unwrap().as_obj().unwrap() {
            assert!(!items.contains(g.as_str()) && aliases.get(g).is_none(), "{g}");
            assert!(v.as_arr().unwrap().iter().all(|x| items.contains(x.as_str().unwrap())), "{g}");
        }
        assert!(arr(n.get("groups").unwrap(), "Songs").len() >= 12);
    }

    #[test]
    fn keys_set_to_anywhere_may_go_to_other_worlds() {
        let d: Data = Data::load().unwrap();
        let ks: Json = export(&d, &preset("keysanity"), "keysanity").unwrap();
        assert!(!local(&ks, "Small Key (Forest Temple)"));
        let def: Json = export(&d, &preset("default"), "default").unwrap();
        assert!(local(&def, "Small Key (Forest Temple)"));
    }

    fn trials(random: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::ganon_trials::RANDOM, crate::settings::Value::Bool(random)).unwrap();
        s
    }

    #[test]
    fn random_ganon_trials_is_refused_for_an_archipelago_world() {
        let d: Data = Data::load().unwrap();
        let e: String = export_with(&d, &trials(true), "custom", SEED, 4).err().unwrap().to_string();
        assert_eq!(e, crate::ganon_trials::NO_AP);
    }

    #[test]
    fn ganon_trials_without_random_exports_as_before() {
        let d: Data = Data::load().unwrap();
        let off: Json = export(&d, &trials(false), "custom").unwrap();
        let def: Json = export(&d, &Settings::default(), "custom").unwrap();
        assert_eq!(off, def);
        assert!(!arr(&off, "free").is_empty());
    }

    #[test]
    fn rolled_settings_only_shuffle_named_locations_and_items() {
        let d: Data = Data::load().unwrap();
        let n: Json = names(&d).unwrap();
        let locs: BS<&str> = arr(&n, "locations").iter().filter_map(|x| x.as_str()).collect();
        let items: BS<&str> = arr(&n, "items").iter().filter_map(|x| x.as_str()).collect();
        let presets = crate::settings::presets::builtin().unwrap();
        let mut rng: Rng = Rng::from_text("ootrr archipelago names");
        let mut done: usize = 0;
        for k in 0..40 {
            let base: Settings = presets[k % presets.len()].apply(&Settings::default()).unwrap();
            let Some(s) = roll(&mut rng, &base, 12) else { continue };
            let Ok(b) = export(&d, &s, "custom") else { continue };
            let w: &Json = b.get("world").unwrap();
            let wl: &[Json] = arr(w, "locs");
            let wi: &[Json] = arr(w, "items");
            for r in arr(&b, "free") {
                let name: &str = wl[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap();
                assert!(locs.contains(name), "{name} is not in the names list");
            }
            for i in arr(&b, "pool") {
                let name: &str = wi[i.as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap();
                assert!(items.contains(name), "{name} is not in the names list");
            }
            done += 1;
        }
        assert!(done >= 10, "only {done} rolled settings exported");
    }

    /// Song from Royal Familys Tomb is a sale spot without the tier wrapper, so the build gives
    /// an upgrade there one fixed tier and refused the slot when the order did not hold. The
    /// export now keeps upgrades off every spot the build would give a fixed tier.
    #[test]
    fn upgrades_stay_off_every_spot_that_gives_a_fixed_tier() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = preset("default");
        s.set("shuffle_songs", crate::settings::model::Value::s("anywhere")).unwrap();
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        let items: &[Json] = arr(b.get("world").unwrap(), "items");
        let deny: Vec<&str> = arr(row(&b, "Song from Royal Familys Tomb"), "deny").iter().map(|i| items[i.as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap()).collect();
        assert!(deny.contains(&"Bomb Bag"), "{deny:?}");
        let chest: Vec<&str> = arr(row(&b, "KF Midos Top Left Chest"), "deny").iter().map(|i| items[i.as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap()).collect();
        assert!(!chest.contains(&"Bomb Bag"));
    }

    #[test]
    fn unticked_places_deny_the_items_you_need_and_mark_the_row_for_other_players_items() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = preset("default");
        s.set("shuffle_songs", crate::settings::model::Value::s("anywhere")).unwrap();
        let plain: Json = export(&d, &s.clone().finish().unwrap(), "custom").unwrap();
        let ticked: Vec<String> = crate::progression_places::BOXES.iter().map(|b| b.0.to_string()).filter(|b| b != "songs").collect();
        s.set(crate::progression_places::SETTING, crate::settings::model::Value::Set(ticked)).unwrap();
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        let spot: &str = "Song from Royal Familys Tomb";
        let deny = |b: &Json| -> Vec<String> {
            let items: &[Json] = arr(b.get("world").unwrap(), "items");
            arr(row(b, spot), "deny").iter().map(|i| items[i.as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap().to_string()).collect()
        };
        let flag = |b: &Json| matches!(row(b, spot).get("noprog"), Some(Json::Bool(true)));
        assert!(flag(&b));
        assert!(!flag(&plain));
        assert!(deny(&b).iter().any(|i| i == "Rutos Letter"));
        assert!(!deny(&plain).iter().any(|i| i == "Rutos Letter"));
        assert!(!deny(&b).iter().any(|i| i == "Rupees (5)"));
        assert!(arr(&plain, "free").iter().all(|r| matches!(r.get("noprog"), Some(Json::Bool(false)))));
    }

    /// A Silver Rupee is counted by the flow of the chest it is found in, which the mailbox
    /// cannot run, so a Silver Rupee placed in another world left this slot unbuildable.
    #[test]
    fn silver_rupees_stay_in_their_own_world() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = preset("full_shuffle");
        s.set("shuffle_silver_rupees", crate::settings::model::Value::Bool(true)).unwrap();
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        for r in &crate::slice::silver::ROOMS {
            assert!(local(&b, r.item), "{}", r.item);
        }
    }

    /// Adult and random starts were refused. Random rolls the same age as the generator, the
    /// settings string keeps "random" so the build rolls it again, and Rauru's spot, given at an
    /// adult new game, stays a shuffled check.
    #[test]
    fn an_adult_or_random_start_exports_and_keeps_its_settings_string() {
        let d: Data = Data::load().unwrap();
        for age in ["adult", "random"] {
            let mut s: Settings = Settings::default();
            s.set(crate::start_age::SETTING, crate::settings::model::Value::s(age)).unwrap();
            s.set(crate::door_gate::SETTING, crate::settings::model::Value::s(crate::door_gate::OPEN)).unwrap();
            let b: Json = export(&d, &s, "custom").unwrap_or_else(|e| panic!("{age}: {e}"));
            assert_eq!(b.get("settings").and_then(|v| v.as_str()), Some(s.encode().unwrap().as_str()), "{age}");
            if age != "adult" {
                continue;
            }
            // A new game gives the item of each skipped spot (Rauru's for an adult), so the build
            // marks those checks then (ap::checks::given) and the client can see each mark.
            let mut full: Settings = preset("full_shuffle");
            full.set(crate::start_age::SETTING, crate::settings::model::Value::s(age)).unwrap();
            full.set(crate::door_gate::SETTING, crate::settings::model::Value::s(crate::door_gate::OPEN)).unwrap();
            let full: Settings = full.finish().unwrap();
            let b: Json = export(&d, &full, "custom").unwrap();
            let locs: &[Json] = arr(b.get("world").unwrap(), "locs");
            let free: Vec<&str> = arr(&b, "free").iter().map(|r| locs[r.get("loc").unwrap().as_i64().unwrap() as usize].get("name").unwrap().as_str().unwrap()).collect();
            let p: Plan = crate::slice::support::plan(&full).unwrap();
            let skipped: Vec<&str> = crate::slice::edit::skipped_locations(&p).into_iter().filter(|l| free.contains(l)).collect();
            assert!(crate::slice::edit::skipped_locations(&p).contains(&crate::story_skip::RAURU_LOC));
            let marks = super::super::checks::wanted(&d, skipped.iter().copied()).unwrap();
            let given: Vec<String> = super::super::checks::given(&p, &marks);
            assert_eq!(given.len(), skipped.len(), "{skipped:?}");
            for l in &skipped {
                assert!(arr(row(&b, l), "flags").contains(&Json::Str(super::super::checks::flag(l))), "{l}");
            }
        }
    }

    #[test]
    fn boss_souls_are_named_and_can_go_to_other_worlds() {
        let d: Data = Data::load().unwrap();
        let n: Json = names(&d).unwrap();
        let items: BS<&str> = arr(&n, "items").iter().filter_map(|x| x.as_str()).collect();
        let give: BS<&str> = arr(&n, "give").iter().filter_map(|x| x.as_str()).collect();
        let mut s: Settings = preset("full_shuffle");
        crate::boss_souls::set(&mut s, crate::boss_souls::Mode::All).unwrap();
        let b: Json = export(&d, &s.finish().unwrap(), "custom").unwrap();
        for boss in crate::boss_souls::Mode::All.bosses() {
            assert!(items.contains(boss.item), "{} is not in the names list", boss.item);
            assert!(give.contains(boss.item), "{} cannot be sent", boss.item);
            assert!(!local(&b, boss.item), "{}", boss.item);
        }
    }

    #[test]
    fn the_names_list_the_eight_new_menu_scrubs() {
        let d: Data = Data::load().unwrap();
        let n: Json = names(&d).unwrap();
        let locs: BS<&str> = arr(&n, "locations").iter().filter_map(|x| x.as_str()).collect();
        for x in [
            "Dodongos Cavern Business Scrub",
            "Bottom of the Well Business Scrub",
            "Shadow Temple Business Scrub",
            "HF Grotto South of LLR Wall Business Scrub Seeds",
            "HF Grotto South of LLR Wall Business Scrub Nuts",
            "HF Grotto South of LLR Wall Business Scrub Bombs",
            "LW Theater Business Scrub Potion",
            "LW Theater Business Scrub Bug",
        ] {
            assert!(locs.contains(x), "{x}");
        }
    }
}
