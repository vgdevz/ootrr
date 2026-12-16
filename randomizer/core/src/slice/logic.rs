use std::collections::HashSet as HS;

use crate::error::{Error as E, Res};
use crate::logic_json::{parse, Json};
use crate::logic_val::{Settings, Val};
use crate::slice::data::{Data, SEP};
use crate::world::{Spec, World};

const SHIMS: &str = include_str!("../../../../data/logic/shims.json");
const SETTINGS: &str = include_str!("../../../../data/logic/settings.json");
const HELPERS: &str = include_str!("../../../../data/logic/LogicHelpers.json");

const TOWER: [&str; 3] = ["Ganons Castle Tower", "Ganons Castle Tower Below Boss", "Ganondorf Boss Room"];

fn unique(files: Vec<Json>) -> Vec<Json> {
    let mut seen: HS<String> = HS::new();
    let mut out: Vec<Json> = Vec::new();
    for f in files {
        let Json::Arr(regions) = f else {
            out.push(f);
            continue;
        };
        let mut rs: Vec<Json> = Vec::with_capacity(regions.len());
        for r in regions {
            let Json::Obj(fields) = r else {
                rs.push(r);
                continue;
            };
            let name: String = fields
                .iter()
                .find(|(k, _)| k == "region_name")
                .and_then(|(_, v)| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut nf: Vec<(String, Json)> = Vec::with_capacity(fields.len());
            for (k, v) in fields {
                if k == "locations"
                    && let Json::Obj(locs) = v
                {
                    let mut nl: Vec<(String, Json)> = Vec::with_capacity(locs.len());
                    for (ln, lr) in locs {
                        let full: String = if seen.contains(&ln) { format!("{ln}{SEP}{name}") } else { ln.clone() };
                        seen.insert(ln);
                        nl.push((full, lr));
                    }
                    nf.push((k, Json::Obj(nl)));
                } else {
                    nf.push((k, v));
                }
            }
            rs.push(Json::Obj(nf));
        }
        out.push(Json::Arr(rs));
    }
    out
}

/// The settings whose "hearts" value makes hearts a condition of the logic.
const HEART_GOALS: [&str; 3] = ["bridge", "lacs_condition", "shuffle_ganon_bosskey"];

pub fn spec(d: &Data, over: &[(&str, &str)]) -> Res<Spec> {
    spec_with(d, over, &[])
}

pub fn spec_with(d: &Data, over: &[(&str, &str)], own: &[&str]) -> Res<Spec> {
    let mut s: Spec = Spec::from_bundle(SHIMS)?;
    s.settings = Settings::from_json(&parse(SETTINGS)?)?;
    for (k, v) in over {
        match v.parse::<i64>() {
            Ok(n) => s.settings.set_int(k, n),
            Err(_) => s.settings.set_str(k, v),
        }
    }
    // Hearts only unlock something under a "hearts" bridge, Light Arrows or Ganon's Boss Key
    // condition. Otherwise they are not progress, so the fill may put them where the logic never
    // goes (a Piece of Heart behind a bean spot nobody can plant).
    let hearts: bool = HEART_GOALS.iter().any(|k| s.settings.get(k) == Some(&Val::Str("hearts".to_string())));
    let soul_mode: crate::enemy_souls::Mode = crate::enemy_souls::mode_of(over);
    let souls: bool = soul_mode == crate::enemy_souls::Mode::Enemies;
    for it in &d.items {
        if crate::enemy_souls::is_item(&it.name) {
            let keep: bool = match soul_mode {
                crate::enemy_souls::Mode::Off => false,
                crate::enemy_souls::Mode::Enemies => !crate::enemy_souls::souls::is_region_item(&it.name),
                crate::enemy_souls::Mode::Regional => crate::enemy_souls::souls::is_region_item(&it.name),
            };
            if !keep {
                continue;
            }
        }
        let heart: bool = crate::slice::generate::HEARTS.iter().any(|h| it.name.starts_with(h));
        s.add_item(&it.name, it.adv && (hearts || !heart), 0);
    }
    if crate::key_rings::wanted(over) {
        s.counts_as = crate::key_rings::counts();
    }
    let kills: bool = crate::enemy_rando::kill_gen::wanted(over);
    let child: bool = crate::child_wallet::wanted(over);
    let skull: Option<u8> = crate::skull_repeat::wallets_of(over).map(|m| m + u8::from(child));
    if let Some(g) = crate::triforce::goal_rule(over) {
        s.goal = g;
    }
    let mut files: Vec<Json> = Vec::new();
    for t in crate::slice::world_files::all() {
        files.push(parse(t)?);
    }
    if kills {
        let rules: Vec<crate::slice::skull_names::Rule> = crate::enemy_rando::kill_gen::GROTTOS.iter().map(|(n, r)| crate::slice::skull_names::Rule { name: n.to_string(), rule: r.to_string() }).collect();
        crate::slice::skull_rules::apply_with(&mut files, &rules)?;
    }
    if crate::slice::skull_rules::wanted(over) {
        crate::slice::skull_rules::apply(&mut files)?;
    }
    crate::slice::soul_rules::apply_mode(&mut files, d, soul_mode)?;
    crate::boss_souls::logic::apply(&mut files, crate::boss_souls::logic::wanted(over))?;
    crate::spots::inject(&mut files, over)?;
    if crate::flow_extra::potion::wanted(over) {
        crate::flow_extra::potion::apply(&mut files)?;
    }
    if crate::scrubs_b::logic::wanted(over) {
        crate::scrubs_b::logic::apply(&mut files)?;
    }
    if let Some(n) = crate::skull_repeat::tokens_of(over) {
        crate::skull_repeat::apply(&mut files, n)?;
    }
    if crate::grotto_shuffle::wanted(over) {
        crate::grotto_shuffle::prepare(&mut files)?;
    }
    crate::wallet_prices::strip(&mut files, own)?;
    let mut helpers: String = HELPERS.to_string();
    if child {
        crate::child_wallet::gate_all(&mut files, &mut helpers, own);
    }
    if let Some(m) = skull {
        helpers = crate::skull_repeat::gate(&helpers, m);
        crate::skull_repeat::gate_all(&mut files, m);
    }
    if kills {
        let mut base: Json = parse(&crate::slice::soul_rules::text(&helpers, souls)?)?;
        if let Json::Obj(fields) = &mut base {
            fields.retain(|(k, _)| !k.starts_with(crate::enemy_rando::kill_gen::PREFIX));
        }
        s.helpers.push(base);
        s.add_helpers(&crate::slice::soul_rules::text(&crate::enemy_rando::kill_gen::helpers()?, souls)?)?;
    } else {
        s.add_helpers(&crate::slice::soul_rules::text(&helpers, souls)?)?;
    }
    if crate::pot_slice::strict::wanted(over) {
        let mut base: Spec = s.clone();
        base.regions.extend(unique(files.clone()));
        let w: World = world_from(base)?;
        let reach: HS<String> = crate::pot_slice::strict::reachable(&w, d)?;
        crate::pot_slice::strict::apply(&mut files, d, &reach)?;
    }
    s.regions.extend(unique(files));
    if crate::slice::no_logic::wanted(over) {
        crate::slice::no_logic::open_all(&mut s.regions);
    }
    Ok(s)
}

pub fn world(d: &Data) -> Res<World> {
    world_with(d, &[])
}

/// A world with the shops left as they are. The vanilla shops still charge their vanilla prices
/// (both tunics cost 600 rupees), so their slots need the same wallet rules a shuffled shop gets.
pub fn world_with(d: &Data, over: &[(&str, &str)]) -> Res<World> {
    world_for(d, over, None, &[])
}

pub fn world_for(d: &Data, over: &[(&str, &str)], lay: Option<&crate::shops::Layout>, priced: &[(String, i32)]) -> Res<World> {
    world_from(world_spec(d, over, lay, priced)?)
}

pub fn world_spec(d: &Data, over: &[(&str, &str)], lay: Option<&crate::shops::Layout>, priced: &[(String, i32)]) -> Res<Spec> {
    let own: Vec<&str> = priced.iter().map(|(n, _)| n.as_str()).collect();
    let mut s: Spec = spec_with(d, over, &own)?;
    let home: crate::shops::Layout;
    let l: &crate::shops::Layout = match lay {
        Some(l) => l,
        None => {
            home = crate::shops::layout::home()?;
            &home
        }
    };
    crate::shops::logic::patch(&mut s, l)?;
    crate::wallet_prices::patch(&mut s, priced)?;
    if crate::slice::no_logic::wanted(over) {
        crate::slice::no_logic::open_all(&mut s.regions);
    }
    Ok(s)
}

pub fn world_from(s: Spec) -> Res<World> {
    let mut w: World = World::build(&s).map_err(|e| E::Msg(format!("logic world: {e}")))?;
    for r in w.regions.iter_mut() {
        if r.dungeon.is_none() && TOWER.contains(&r.name.as_str()) {
            r.dungeon = Some("Ganons Castle".to_string());
        }
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic_items::ItemId;
    use crate::rules::{eval, Age, Ctx, Rule};
    use crate::search::{explore, Search};
    use crate::slice::fill::vanilla_place;
    use crate::world::{Exit, Placement};

    #[test]
    fn the_vanilla_world_builds_strictly() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        assert!(w.real.len() > 1000);
        assert!(w.loc("Deku Tree Map Chest").is_some());
        assert!(w.loc("Ganon").is_some());
    }

    fn vanilla_without(w: &World, d: &Data, gone: &[&str]) -> Placement {
        let mut p: Placement = vanilla_place(w, d).unwrap();
        let g: Vec<ItemId> = gone.iter().map(|n| w.item(n).unwrap()).collect();
        let f: ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| g.contains(&i)) {
                p.put(*l, f);
            }
        }
        p
    }

    fn gauntlets(w: &World) -> Vec<ItemId> {
        vec![w.item("Progressive Strength Upgrade").unwrap(); 3]
    }

    fn seen(s: &Search, w: &World, name: &str) -> bool {
        s.loc_access(w.loc(name).unwrap())
    }

    fn holds(r: &Rule, c: &Ctx) -> bool {
        r.always || (!r.never && eval(&r.node, c))
    }

    fn exit_open(s: &Search, w: &World, name: &str, a: Age) -> bool {
        let x: &Exit = w.exits.iter().find(|x| x.name == name).unwrap();
        let c: Ctx = Ctx { cnt: &s.cnt, age: Some(a), tod: 0, region: x.from, q: Some(s) };
        holds(&x.rule, &c)
    }

    #[test]
    fn an_open_door_of_time_reaches_the_master_sword_without_the_song_of_time() {
        let d: Data = Data::load().unwrap();
        let closed: World = world(&d).unwrap();
        let s: Search = explore(&closed, &vanilla_without(&closed, &d, &["Song of Time"]), &gauntlets(&closed));
        assert!(!seen(&s, &closed, "Master Sword Pedestal"));
        let open: World = world_with(&d, &[("open_door_of_time", "open")]).unwrap();
        let s: Search = explore(&open, &vanilla_without(&open, &d, &["Song of Time"]), &gauntlets(&open));
        assert!(seen(&s, &open, "Master Sword Pedestal"));
    }

    #[test]
    fn the_door_of_time_requirement_moves_zeldas_escape() {
        let d: Data = Data::load().unwrap();
        let reach = |pairs: &[(&str, &str)], gone: &[&str]| -> bool {
            let w: World = world_with(&d, pairs).unwrap();
            let s: Search = explore(&w, &vanilla_without(&w, &d, gone), &gauntlets(&w));
            seen(&s, &w, "HF Ocarina of Time Item")
        };
        assert!(reach(&[], &["Zora Sapphire"]));
        assert!(!reach(&[("door_of_time_condition", "stones")], &["Zora Sapphire"]));
        assert!(reach(&[("door_of_time_condition", "stones")], &[]));
        assert!(reach(&[("door_of_time_condition", "stones"), ("door_of_time_escape", "moat")], &["Zora Sapphire"]));
        let songless: World = world_with(&d, &[("open_door_of_time", "req")]).unwrap();
        let s: Search = explore(&songless, &vanilla_without(&songless, &d, &["Song of Time"]), &gauntlets(&songless));
        assert!(seen(&s, &songless, "Master Sword Pedestal"));
        let classic: World = world_with(&d, &[("open_door_of_time", "req"), ("door_of_time_condition", "stones")]).unwrap();
        let sword = |gone: &[&str]| -> bool {
            let s: Search = explore(&classic, &vanilla_without(&classic, &d, gone), &gauntlets(&classic));
            seen(&s, &classic, "Master Sword Pedestal")
        };
        assert!(sword(&["Song of Time"]));
        assert!(!sword(&["Song of Time", "Zora Sapphire"]));
    }

    #[test]
    fn every_audit_gate_can_be_satisfied_in_the_vanilla_world() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let s: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &gauntlets(&w));
        for n in [
            "Water Temple Gate Open from Ice Cavern End",
            "Light Arrows Scene Done from Temple of Time",
            "Defeat Bongo Bongo from Bongo Bongo Boss Room",
            "Defeat Twinrova from Twinrova Boss Room",
            "Defeat Phantom Ganon from Phantom Ganon Boss Room",
            "ToT Light Arrows Cutscene",
            "Sheik at Temple",
            "Colossus Great Fairy Reward",
            "OGC Great Fairy Reward",
            "Big Poe Kill",
            "LH Sun",
            "Market Lost Dog",
            "HF Ocarina of Time Item",
            "Song from Ocarina of Time",
            "Water Temple Map Chest",
        ] {
            assert!(seen(&s, &w, n), "{n}");
        }
        for r in ["Water Temple Lobby", "Market Bombchu Shop", "Ganons Castle Grounds"] {
            assert!(s.region_reached(w.region(r).unwrap(), None), "{r}");
        }
        assert!(exit_open(&s, &w, "ZR Front -> Zora River", Age::Adult));
        assert!(exit_open(&s, &w, "ZR Front -> Zora River", Age::Child));
        assert!(s.won());
    }

    #[test]
    fn open_kakariko_opens_the_death_mountain_gate_for_a_child_without_the_letter() {
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        let shut: World = world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
        s.set("open_forest", crate::settings::Value::s("open")).unwrap();
        s.set("open_kakariko", crate::settings::Value::s("open")).unwrap();
        let open: World = world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
        let gate: &str = "Kakariko Village -> Kak Behind Gate";
        let a: Search = explore(&shut, &vanilla_without(&shut, &d, &["Zeldas Letter"]), &[]);
        let b: Search = explore(&open, &vanilla_without(&open, &d, &["Zeldas Letter"]), &[]);
        assert!(!exit_open(&a, &shut, gate, Age::Child));
        assert!(exit_open(&b, &open, gate, Age::Child));
        assert!(exit_open(&a, &shut, gate, Age::Adult));
        let c: Search = explore(&shut, &vanilla_place(&shut, &d).unwrap(), &[]);
        assert!(exit_open(&c, &shut, gate, Age::Child));
    }

    #[test]
    fn the_mask_shop_needs_no_letter_once_the_gate_starts_open() {
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        let shut: World = world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
        s.set("open_forest", crate::settings::Value::s("open")).unwrap();
        s.set("open_kakariko", crate::settings::Value::s("open")).unwrap();
        let open: World = world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
        let door: &str = "Market Mask Shop -> Market Mask Shop Storefront";
        let a: Search = explore(&shut, &vanilla_without(&shut, &d, &["Zeldas Letter"]), &[]);
        let b: Search = explore(&open, &vanilla_without(&open, &d, &["Zeldas Letter"]), &[]);
        assert!(!exit_open(&a, &shut, door, Age::Child));
        assert!(exit_open(&b, &open, door, Age::Child));
    }

    #[test]
    fn every_fountain_and_the_summit_owl_open_without_dins_fire() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let all: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &gauntlets(&w));
        let cut: Search = explore(&w, &vanilla_without(&w, &d, &["Dins Fire"]), &gauntlets(&w));
        let mute: Search = explore(&w, &vanilla_without(&w, &d, &["Zeldas Lullaby"]), &gauntlets(&w));
        let poor: Search = explore(&w, &vanilla_without(&w, &d, &["Progressive Wallet"]), &gauntlets(&w));
        for n in ["HC Great Fairy Reward", "ZF Great Fairy Reward", "DMC Great Fairy Reward", "Colossus Great Fairy Reward", "OGC Great Fairy Reward", "DMT Great Fairy Reward"] {
            assert!(seen(&all, &w, n), "{n}");
            assert!(seen(&cut, &w, n), "{n}");
            assert!(!seen(&mute, &w, n), "{n}");
            assert_eq!(seen(&poor, &w, n), !n.starts_with("Colossus") && !n.starts_with("OGC"), "{n}");
        }
        let owl: &str = "Death Mountain Summit -> DMT Owl Flight";
        assert!(exit_open(&all, &w, owl, Age::Child));
        assert!(exit_open(&cut, &w, owl, Age::Child));
        assert!(!exit_open(&all, &w, owl, Age::Adult));
    }

    #[test]
    fn the_wallet_and_hookshot_gates_bind() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let s: Search = explore(&w, &vanilla_without(&w, &d, &["Progressive Wallet"]), &gauntlets(&w));
        assert!(!seen(&s, &w, "Colossus Great Fairy Reward"));
        assert!(!seen(&s, &w, "OGC Great Fairy Reward"));
        let s: Search = explore(&w, &vanilla_without(&w, &d, &["Progressive Hookshot"]), &[]);
        assert!(!seen(&s, &w, "Big Poe Kill"));
        assert!(!s.region_reached(w.region("Water Temple Lobby").unwrap(), None));
    }

    #[test]
    fn the_starting_wallet_pays_medigoron_granny_and_the_carpet_seller() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let s: Search = explore(&w, &vanilla_without(&w, &d, &["Progressive Wallet"]), &gauntlets(&w));
        for n in ["GC Medigoron", "Kak Granny Buy Blue Potion", "Wasteland Bombchu Salesman"] {
            assert!(seen(&s, &w, n), "{n}");
        }
    }

    #[test]
    fn hidden_grottos_open_without_the_stone_of_agony() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let mut sp: Spec = spec(&d, &[]).unwrap();
        sp.settings.set_bool("logic_grottos_without_agony", false);
        let old: World = world_from(sp).unwrap();
        let s: Search = explore(&w, &vanilla_without(&w, &d, &["Stone of Agony"]), &gauntlets(&w));
        let o: Search = explore(&old, &vanilla_without(&old, &d, &["Stone of Agony"]), &gauntlets(&old));
        for r in ["HF Inside Fence Grotto", "HF Cow Grotto", "Kak Redead Grotto", "KF Storms Grotto", "ZR Storms Grotto", "DMT Storms Grotto"] {
            assert!(s.region_reached(w.region(r).unwrap(), None), "{r}");
            assert!(!o.region_reached(old.region(r).unwrap(), None), "{r}");
        }
        assert!(s.won() && o.won());
    }

    // The Market Potion Shop shelves want a child with a bottle (the keeper sells after his bottle
    // business); the meeting with Zelda is not asked for.
    #[test]
    fn the_market_potion_shop_shelves_want_a_child_with_a_bottle() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let all: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &[]);
        let unmet: Search = explore(&w, &vanilla_without(&w, &d, &["Weird Egg"]), &[]);
        let bottles: Vec<&str> = ["Bottle", "Bottle with Milk", "Rutos Letter", "Bottle with Red Potion", "Bottle with Green Potion", "Bottle with Blue Potion", "Bottle with Fairy", "Bottle with Fish", "Bottle with Blue Fire", "Bottle with Bugs", "Bottle with Poe", "Bottle with Big Poe"]
            .into_iter()
            .filter(|b| w.item(b).is_some())
            .collect();
        let dry: Search = explore(&w, &vanilla_without(&w, &d, &bottles), &[]);
        let shelves: Vec<&str> = w.locs.iter().map(|l| l.name.as_str()).filter(|n| crate::flow_extra::potion::shelf(n)).collect();
        assert_eq!(shelves.len(), 8);
        let shop: crate::world::RegionId = w.region("Market Potion Shop").unwrap();
        for n in shelves {
            assert!(seen(&all, &w, n), "{n}");
            assert!(seen(&unmet, &w, n), "{n}");
            assert!(!seen(&dry, &w, n), "{n}");
        }
        assert!(dry.region_reached(shop, None), "the shop itself is reached without a bottle");
    }

    #[test]
    fn the_water_temple_gate_needs_no_ice_cavern() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let boots: ItemId = w.item("Iron Boots").unwrap();
        let lobby: usize = w.region("Water Temple Lobby").unwrap();
        let cut: Placement = vanilla_without(&w, &d, &["Silver Rupee (Ice Cavern Push Block)", "Silver Rupee Pouch (Ice Cavern Push Block)"]);
        let s: Search = explore(&w, &cut, &[boots]);
        assert!(!seen(&s, &w, "Water Temple Gate Open from Ice Cavern End"));
        assert!(s.region_reached(lobby, None));
        let s: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &[boots]);
        assert!(seen(&s, &w, "Water Temple Gate Open from Ice Cavern End"));
        assert!(s.region_reached(lobby, None));
    }

    const REAL_KEYS: [(&str, &str, usize); 4] = [
        ("Small Key (Forest Temple)", "Forest Temple", 5),
        ("Small Key (Water Temple)", "Water Temple", 4),
        ("Small Key (Bottom of the Well)", "Bottom of the Well", 2),
        ("Small Key (Ganons Castle)", "Ganons Castle", 1),
    ];

    fn count_in(w: &World, p: &Placement, item: &str) -> usize {
        let i: ItemId = w.item(item).unwrap();
        w.real.iter().filter(|l| p.get(**l) == Some(i)).count()
    }

    fn all_but(w: &World, skip: &str) -> Vec<ItemId> {
        let mut out: Vec<ItemId> = Vec::new();
        for (i, n) in w.items.names.iter().enumerate() {
            if w.items.adv[i] && !n.starts_with(skip) {
                out.extend([i; 3]);
            }
        }
        out
    }

    #[test]
    fn the_remake_key_counts_are_truthful() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let p: Placement = vanilla_place(&w, &d).unwrap();
        for (k, _, n) in REAL_KEYS {
            assert_eq!(count_in(&w, &p, k), n, "{k}");
        }
        for gone in ["Water Temple Cracked Wall Chest", "Water Temple River Chest"] {
            assert!(w.loc(gone).is_none(), "{gone}");
        }
        for k in ["Water Temple East Basement Torches Chest", "Water Temple East Second Floor Bombable Wall Room Chest", "Water Temple Dragon Chest", "Water Temple North Eye Switch Chest"] {
            assert_eq!(d.vanilla_of(k), Some("Small Key (Water Temple)"), "{k}");
        }
    }

    // Under the shuffled layout the Water key chests are always shuffled (dungeon_items::
    // chest_conflict refuses the rest), so its keys are handed out instead of sitting in them.
    #[test]
    fn the_real_keys_open_every_dungeon_location_under_both_layouts() {
        let d: Data = Data::load().unwrap();
        for lay in ["vanilla", "shuffled"] {
            let w: World = world_with(&d, &[("water_key_layout", lay)]).unwrap();
            let v: Placement = vanilla_place(&w, &d).unwrap();
            for (k, dg, n) in REAL_KEYS {
                let mut p: Placement = v.clone();
                let mut more: Vec<ItemId> = all_but(&w, k);
                if lay == "shuffled" && dg == "Water Temple" {
                    let key: ItemId = w.item(k).unwrap();
                    for l in w.real.iter().filter(|l| v.get(**l) == Some(key)) {
                        p.item[*l] = None;
                    }
                    more.extend(vec![key; n]);
                }
                let s: Search = explore(&w, &p, &more);
                for l in w.real.iter().filter(|l| w.regions[w.locs[**l].region].dungeon.as_deref() == Some(dg)) {
                    assert!(s.loc_access(*l), "{lay} {}", w.locs[*l].name);
                }
            }
        }
    }

    #[test]
    fn three_water_keys_never_open_the_strict_water_doors() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[("water_key_layout", "shuffled")]).unwrap();
        let k: ItemId = w.item("Small Key (Water Temple)").unwrap();
        let mut p: Placement = vanilla_place(&w, &d).unwrap();
        for l in &w.real {
            if p.get(*l) == Some(k) {
                p.item[*l] = None;
            }
        }
        let mut extra: Vec<ItemId> = all_but(&w, "Small Key (Water Temple)");
        extra.extend([k; 3]);
        let s: Search = explore(&w, &p, &extra);
        assert!(!s.region_reached(w.region("Water Temple Falling Platform Room").unwrap(), None));
        assert!(!s.region_reached(w.region("Water Temple North Basement").unwrap(), None));
        extra.push(k);
        let s: Search = explore(&w, &p, &extra);
        assert!(s.region_reached(w.region("Water Temple Dark Link Region").unwrap(), None));
        assert!(s.region_reached(w.region("Water Temple Boss Key Chest Room").unwrap(), None));
    }

    fn opens_with(d: &Data, lay: &str, key: &str, n: usize, at: &str) -> bool {
        let w: World = world_with(d, &[("fire_key_layout", lay), ("water_key_layout", lay), ("spirit_key_layout", lay)]).unwrap();
        let k: ItemId = w.item(key).unwrap();
        let mut p: Placement = vanilla_place(&w, d).unwrap();
        for l in &w.real {
            if p.get(*l) == Some(k) {
                p.item[*l] = None;
            }
        }
        let mut extra: Vec<ItemId> = all_but(&w, key);
        extra.extend(vec![k; n]);
        let s: Search = explore(&w, &p, &extra);
        match w.loc(at) {
            Some(l) => s.loc_access(l),
            None => s.region_reached(w.region(at).unwrap(), None),
        }
    }

    #[test]
    fn every_remake_small_key_door_costs_its_place_in_the_chain() {
        let d: Data = Data::load().unwrap();
        let locks: [(&str, usize, &str); 11] = [
            ("Small Key (Forest Temple)", 1, "Forest Temple First Stalfos Chest"),
            ("Small Key (Forest Temple)", 1, "Forest Temple Central Area"),
            ("Small Key (Forest Temple)", 2, "Forest Temple Eye Switch Chest"),
            ("Small Key (Forest Temple)", 3, "Forest Temple Boss Key Chest"),
            ("Small Key (Forest Temple)", 3, "Forest Temple Bow Chest"),
            ("Small Key (Forest Temple)", 4, "Forest Temple Blue Poe Chest"),
            ("Small Key (Shadow Temple)", 5, "Shadow Temple Boss Key Chest"),
            ("Small Key (Shadow Temple)", 5, "Shadow Temple Spike Walls Left Chest"),
            ("Small Key (Fire Temple)", 8, "Fire Temple Boss Key Chest"),
            ("Small Key (Fire Temple)", 8, "Fire Temple Flare Dancer Chest"),
            ("Small Key (Water Temple)", 4, "Water Temple North Basement"),
        ];
        for lay in ["vanilla", "shuffled"] {
            for (key, n, at) in locks {
                assert!(!opens_with(&d, lay, key, n - 1, at), "{lay} {at} opens with {}", n - 1);
                assert!(opens_with(&d, lay, key, n, at), "{lay} {at} stays shut with {n}");
            }
            assert!(opens_with(&d, lay, "Small Key (Shadow Temple)", 4, "Bongo Bongo Boss Room"), "{lay}");
        }
    }

    #[test]
    fn an_unlocked_first_forest_door_takes_one_key_off_every_later_door() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[crate::slice::support::FOREST_FIRST]).unwrap();
        let key: &str = "Small Key (Forest Temple)";
        let k: ItemId = w.item(key).unwrap();
        let mut p: Placement = vanilla_place(&w, &d).unwrap();
        for l in &w.real {
            if p.get(*l) == Some(k) {
                p.item[*l] = None;
            }
        }
        for (n, at) in [(0, "Forest Temple First Stalfos Chest"), (1, "Forest Temple Eye Switch Chest"), (2, "Forest Temple Boss Key Chest"), (2, "Forest Temple Bow Chest"), (3, "Forest Temple Blue Poe Chest"), (4, "Forest Temple Falling Ceiling Room Chest")] {
            let l: crate::world::LocId = w.loc(at).unwrap();
            let mut extra: Vec<ItemId> = all_but(&w, key);
            extra.extend(vec![k; n]);
            assert!(explore(&w, &p, &extra).loc_access(l), "{at} stays shut with {n}");
            if n > 0 {
                let mut less: Vec<ItemId> = all_but(&w, key);
                less.extend(vec![k; n - 1]);
                assert!(!explore(&w, &p, &less).loc_access(l), "{at} opens with {}", n - 1);
            }
        }
    }

    fn final_count(w: &World, d: &Data, placed:&std::collections::BTreeMap<String, String>, item: &str) -> usize {
        let v: Placement = vanilla_place(w, d).unwrap();
        let i: ItemId = w.item(item).unwrap();
        let kept: usize = w.real.iter().filter(|l| v.get(**l) == Some(i) && !placed.contains_key(&w.locs[**l].name)).count();
        kept + placed.values().filter(|x| x.as_str() == item).count()
    }

    #[test]
    fn vanilla_layout_and_roaming_key_seeds_hold_exactly_the_real_keys() {
        let d: Data = Data::load().unwrap();
        for (mode, chests) in [("dungeon", "all"), ("dungeon", "dungeons"), ("any_dungeon", "all"), ("keysanity", "all")] {
            let remake: &str = chests;
            let mut s: crate::settings::Settings = crate::settings::Settings::default();
            s.set("shuffle_smallkeys", crate::settings::Value::s(mode)).unwrap();
            s.set("shuffle_chests", crate::settings::Value::s(chests)).unwrap();
            let g: crate::slice::Generated = crate::slice::generate::generate_data(&d, &s, "keys1", &crate::slice::GenOpts::default()).unwrap();
            let w: World = world_with(&d, &crate::slice::support::plan(&s).unwrap().logic()).unwrap();
            let placed: std::collections::BTreeMap<String, String> = g.seed_file.placements.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (k, _, n) in REAL_KEYS {
                // Own dungeon keys leave the Forest and Water Temples one key short, for their unlocked doors.
                let n: usize = if mode == "dungeon" && crate::start_items::pool::SPARE_KEYS.iter().any(|(s, _, _)| *s == k) { n - 1 } else { n };
                assert_eq!(final_count(&w, &d, &placed, k), n, "{mode} {remake} {k}");
            }
        }
    }

    #[test]
    fn the_zora_river_wall_needs_a_blast_or_a_smash_as_a_child() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let s: Search = explore(&w, &vanilla_without(&w, &d, &["Bomb Bag"]), &[]);
        // Adult climbs past the boulders.
        assert!(exit_open(&s, &w, "ZR Front -> Zora River", Age::Adult));
        assert!(!exit_open(&s, &w, "ZR Front -> Zora River", Age::Child));
    }

    #[test]
    fn spells_the_lens_and_the_arrows_need_the_meter_item_and_nothing_else_gives_one() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        let every: Vec<ItemId> = w.items.names.iter().enumerate().filter(|(i, _)| w.items.adv[*i]).flat_map(|(i, _)| [i; 3]).collect();
        let without: Vec<ItemId> = w.items.names.iter().enumerate().filter(|(i, n)| w.items.adv[*i] && !n.starts_with("Magic Meter")).flat_map(|(i, _)| [i; 3]).collect();
        for spell in ["Dins Fire", "Farores Wind", "Nayrus Love", "Lens of Truth", "Fire Arrows", "Light Arrows", "Ice Arrows"] {
            assert!(w.item(spell).is_some_and(|i| without.contains(&i)), "{spell}");
        }
        let reached = |s: &Search| w.real.iter().filter(|l| s.loc_access(**l)).count();
        let rich: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &every);
        let bare: Search = explore(&w, &vanilla_without(&w, &d, &["Magic Meter"]), &without);
        assert!(reached(&bare) < reached(&rich));
    }

    const FOUNTAINS: [&str; 2] = ["Colossus Great Fairy Reward", "OGC Great Fairy Reward"];

    #[test]
    fn with_nothing_owned_the_two_wallet_fountains_keep_their_rules() {
        let d: Data = Data::load().unwrap();
        let plain: Spec = spec_with(&d, &[], &[]).unwrap();
        let kid: Spec = spec_with(&d, &[(crate::child_wallet::LOGIC, "true")], &[]).unwrap();
        for f in FOUNTAINS {
            assert_eq!(crate::shops::logic::tests::rule_in(&plain, f), "can_play(Zeldas_Lullaby) and Progressive_Wallet", "{f}");
            assert_eq!(crate::shops::logic::tests::rule_in(&kid, f), "can_play(Zeldas_Lullaby) and (Progressive_Wallet, 2)", "{f}");
        }
    }

    #[test]
    fn an_owned_wallet_fountain_loses_its_fixed_wallet_need_with_and_without_the_child_wallet() {
        let d: Data = Data::load().unwrap();
        for over in [vec![], vec![(crate::child_wallet::LOGIC, "true")]] {
            let s: Spec = spec_with(&d, &over, &FOUNTAINS).unwrap();
            for f in FOUNTAINS {
                assert_eq!(crate::shops::logic::tests::rule_in(&s, f), "can_play(Zeldas_Lullaby)", "{over:?} {f}");
            }
        }
    }

    fn rule_hash(w: &World) -> u64 {
        let t: String = w.locs.iter().map(|l| format!("{}|{}|{}|{:?}\n", l.name, l.rule.always, l.rule.never, l.rule.node)).collect();
        crate::rng::Rng::from_text(&t).next_u64()
    }

    const WORLD_PINS: [u64; 8] = [
        7990037680855097581, 8555563916866948250, 10101789253493380376, 10101789253493380376,
        11929210321423085734, 7069884690691213599, 10101789253493380376, 10101789253493380376,
    ];

    #[test]
    fn an_empty_priced_list_builds_the_same_rules_as_before() {
        let d: Data = Data::load().unwrap();
        let m: crate::shops::Layout = crate::shops::layout::make(
            &crate::shops::plan::Opts { level: crate::shops::plan::Level::Deals(4), prices: crate::shops::plan::Prices::Weighted, min: 10, max: 300, kinds: crate::shops::plan::Kinds::default() },
            "world pin",
            crate::shops::layout::Room::any(64),
        )
        .unwrap();
        let md: Data = crate::shops::logic::data_with(&d, &m).unwrap();
        let nl: (&str, &str) = (crate::slice::no_logic::LOGIC_KEY, "true");
        let c: (&str, &str) = (crate::child_wallet::LOGIC, "true");
        let overs: [Vec<(&str, &str)>; 4] = [vec![], vec![nl], vec![c], vec![nl, c]];
        let mut got: Vec<u64> = Vec::new();
        for o in &overs {
            got.push(rule_hash(&world_for(&d, o, None, &[]).unwrap()));
            got.push(rule_hash(&world_for(&md, o, Some(&m), &[]).unwrap()));
        }
        assert_eq!(got, WORLD_PINS.to_vec());
    }

    #[test]
    fn the_logic_files_never_let_a_magic_item_stand_in_for_the_meter() {
        use std::path::{Path, PathBuf};
        let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/logic");
        let squeeze = |s: &str| s.split_whitespace().collect::<Vec<&str>>().join(" ");
        let h: String = squeeze(&std::fs::read_to_string(dir.join("LogicHelpers.json")).unwrap());
        assert!(h.contains("\"can_use(item)\": \"(_is_magic_item(item) and item and Magic_Meter) or (_is_adult_item(item)"));
        assert!(h.contains("or (_is_magic_arrow(item) and is_adult and item and Bow and Magic_Meter)"));
        assert!(h.contains("\"_is_magic_item(item)\": \"item == Dins_Fire or item == Farores_Wind or item == Nayrus_Love or item == Lens_of_Truth\""));
        assert!(h.contains("\"_is_magic_arrow(item)\": \"item == Fire_Arrows or item == Light_Arrows or item == Blue_Fire_Arrows\""));
        assert_eq!(h.matches("magic_spell").count(), 3);
        let mut raw: Vec<String> = Vec::new();
        let mut rest: String = String::new();
        let mut files: Vec<PathBuf> = Vec::new();
        walk(&dir.join("World"), &mut files);
        files.sort();
        for f in files {
            for line in std::fs::read_to_string(&f).unwrap().lines() {
                let plain: String = line.replace("(Magic_Meter and Fire_Arrows)", "");
                let mut t: String = plain.clone();
                for g in ["Dins_Fire", "Farores_Wind", "Nayrus_Love", "Lens_of_Truth", "Fire_Arrows", "Ice_Arrows", "Light_Arrows", "Blue_Fire_Arrows"] {
                    t = t.replace(&format!("can_use({g})"), "");
                }
                if t.contains("Dins_Fire") {
                    raw.push(t.trim().split('"').nth(1).unwrap_or("").to_string());
                }
                rest.push_str(&t.replace("Dins_Fire", ""));
            }
        }
        assert!(raw.is_empty(), "{raw:?}");
        for g in ["Farores_Wind", "Nayrus_Love", "Lens_of_Truth", "Fire_Arrows", "Ice_Arrows", "Light_Arrows", "Blue_Fire_Arrows"] {
            assert!(!rest.contains(g), "{g}");
        }
    }

    const PROBE: &str = "Sword Probe";
    const SWORD_ON: [(&str, &str); 1] = [(crate::master_sword::SETTING, "true")];
    const COMBAT: [&str; 11] = [
        "can_cut_shrubs",
        "can_stun_deku",
        "can_mow_the_lawn",
        "can_finish_boss",
        "can_jumpslash",
        "can_kill_stalfos",
        "can_kill_wolfos",
        "can_kill_redead",
        "can_kill_skulltula",
        "can_kill_iron_knuckle",
        "can_kill_freezard",
    ];
    const PROBED: [&str; 12] = [
        "can_cut_shrubs",
        "can_stun_deku",
        "can_mow_the_lawn",
        "can_finish_boss",
        "can_jumpslash",
        "can_kill_stalfos",
        "can_kill_wolfos",
        "can_kill_redead",
        "can_kill_skulltula",
        "can_kill_iron_knuckle",
        "can_kill_freezard",
        "can_kill_keese",
    ];
    const ARMED: [&str; 3] = ["armed_sword", "armed_melee", "armed_any"];
    const CHILD_GEAR: [&str; 6] = ["Kokiri Sword", "Buy Deku Stick (1)", "Deku Stick Drop", "Slingshot", "Boomerang", "Deku Shield"];
    const ITEM_COUNTS: [(&[(&str, &str)], usize); 3] = [
        (&[], 448),
        (&[(crate::pot_slice::strict::LOGIC_KEY, crate::pot_slice::strict::ON)], 584),
        (&[(crate::slice::skull_rules::KEY, crate::slice::skull_rules::ON)], 448),
    ];

    fn probe_world(d: &Data, over: &[(&str, &str)], names: &[&str]) -> World {
        let mut s: Spec = spec(d, over).unwrap();
        let locs: Vec<(String, Json)> = names.iter().map(|n| (format!("{PROBE} {n}"), Json::Str(n.to_string()))).collect();
        let r: Json = Json::Obj(vec![("region_name".to_string(), Json::Str(PROBE.to_string())), ("locations".to_string(), Json::Obj(locs))]);
        s.regions.push(Json::Arr(vec![r]));
        world_from(s).unwrap()
    }

    fn passes(w: &World, name: &str, a: Age, items: &[&str]) -> bool {
        rule_at(w, &format!("{PROBE} {name}"), a, 0, items)
    }

    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).unwrap() {
            let p: std::path::PathBuf = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }

    fn held(w: &World, items: &[&str]) -> Vec<u32> {
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for i in items {
            cnt[w.item(i).unwrap()] += 1;
        }
        cnt
    }

    fn rule_at(w: &World, name: &str, a: Age, tod: u8, items: &[&str]) -> bool {
        let cnt: Vec<u32> = held(w, items);
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Ctx = Ctx { cnt: &cnt, age: Some(a), tod, region: l.region, q: None };
        holds(&l.rule, &c)
    }

    fn exit_at(w: &World, to: &str, a: Age, items: &[&str]) -> bool {
        let end: String = format!(" -> {to}");
        let xs: Vec<&Exit> = w.exits.iter().filter(|x| x.name.ends_with(&end)).collect();
        assert_eq!(xs.len(), 1, "{to}");
        let cnt: Vec<u32> = held(w, items);
        let c: Ctx = Ctx { cnt: &cnt, age: Some(a), tod: 0, region: xs[0].from, q: None };
        holds(&xs[0].rule, &c)
    }

    fn exit_from(w: &World, from: &str, to: &str, a: Age, items: &[&str]) -> bool {
        let n: String = format!("{from} -> {to}");
        let xs: Vec<&Exit> = w.exits.iter().filter(|x| x.name == n).collect();
        assert_eq!(xs.len(), 1, "{n}");
        let cnt: Vec<u32> = held(w, items);
        let c: Ctx = Ctx { cnt: &cnt, age: Some(a), tod: 0, region: xs[0].from, q: None };
        holds(&xs[0].rule, &c)
    }

    fn note(bad: &mut Vec<String>, what: &str, got: bool, want: bool) {
        if got != want {
            bad.push(format!("{what}: got {got}, want {want}"));
        }
    }

    fn plus<'a>(base: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
        base.iter().chain(more.iter()).copied().collect()
    }

    fn reach(d: &Data, over: &[(&str, &str)], gone: &[&str], more: &[&str], names: &[&str]) -> (Vec<bool>, bool) {
        let w: World = world_with(d, over).unwrap();
        let mut extra: Vec<ItemId> = gauntlets(&w);
        extra.extend(more.iter().map(|n| w.item(n).unwrap()));
        let s: Search = explore(&w, &vanilla_without(&w, d, gone), &extra);
        (names.iter().map(|n| seen(&s, &w, n)).collect(), s.won())
    }

    fn note_all(bad: &mut Vec<String>, what: &str, names: &[&str], got: &[bool], want: bool) {
        for (n, g) in names.iter().zip(got) {
            note(bad, &format!("{what}: {n} reached"), *g, want);
        }
    }

    const SWORDS: [&str; 2] = ["Master Sword", "Biggoron Sword"];
    const SWORD_GATED: [&str; 4] = ["Forest Temple First Stalfos Chest", "Bongo Bongo", "Morpha", "Phantom Ganon"];
    const WEAPON_GATED: [&str; 4] = ["Forest Temple Bow Chest", "Water Temple Longshot Chest", "Fire Temple Megaton Hammer Chest", "Twinrova"];
    const SKULLS_ON: [(&str, &str); 2] = [(crate::master_sword::SETTING, "true"), (crate::slice::skull_rules::KEY, crate::slice::skull_rules::ON)];

    #[test]
    fn the_stalfos_chests_need_an_adult_weapon_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let cases: [(Age, &[&str], bool); 6] = [
            (Age::Adult, &[], false),
            (Age::Adult, &["Kokiri Sword"], false),
            (Age::Adult, &["Master Sword"], true),
            (Age::Adult, &["Biggoron Sword"], true),
            (Age::Adult, &["Megaton Hammer"], true),
            (Age::Child, &["Kokiri Sword"], true),
        ];
        let mut bad: Vec<String> = Vec::new();
        for n in ["Forest Temple First Stalfos Chest", "Gerudo Training Ground Stalfos Chest"] {
            for (i, (a, items, want)) in cases.iter().enumerate() {
                note(&mut bad, &format!("{n} case {i} {items:?}"), rule_at(&w, n, *a, 0, items), *want);
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn three_bosses_fall_only_to_an_adult_sword_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let kit: [&str; 5] = ["Progressive Hookshot", "Bow", "Lens of Truth", "Magic Meter", "Megaton Hammer"];
        let mut bad: Vec<String> = Vec::new();
        for n in ["Defeat Bongo Bongo from Bongo Bongo Boss Room", "Defeat Morpha from Morpha Boss Room", "Defeat Phantom Ganon from Phantom Ganon Boss Room"] {
            note(&mut bad, &format!("{n} no sword"), rule_at(&w, n, Age::Adult, 0, &kit), false);
            note(&mut bad, &format!("{n} Biggoron Sword"), rule_at(&w, n, Age::Adult, 0, &plus(&kit, &["Biggoron Sword"])), true);
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_sword_fights_stay_shut_without_an_adult_sword_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let mut bad: Vec<String> = Vec::new();
        let (none, _): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &SWORDS, &[], &SWORD_GATED);
        note_all(&mut bad, "no sword", &SWORD_GATED, &none, false);
        let (big, won): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &SWORDS, &["Biggoron Sword"], &SWORD_GATED);
        note_all(&mut bad, "Biggoron Sword", &SWORD_GATED, &big, true);
        note(&mut bad, "Biggoron Sword: won", won, false);
        let (master, _): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &SWORDS, &["Master Sword"], &SWORD_GATED);
        note_all(&mut bad, "Master Sword", &SWORD_GATED, &master, true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_sword_fights_open_without_an_adult_sword_while_the_master_sword_is_not_shuffled() {
        let d: Data = Data::load().unwrap();
        let (got, _): (Vec<bool>, bool) = reach(&d, &[], &SWORDS, &[], &SWORD_GATED);
        assert_eq!(got, vec![true; 4]);
    }

    #[test]
    fn no_logic_line_lets_an_adult_stand_in_for_the_kokiri_sword() {
        use std::path::{Path, PathBuf};
        let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut files: Vec<PathBuf> = Vec::new();
        walk(&dir.join("logic/World"), &mut files);
        files.sort();
        files.extend([dir.join("logic/LogicHelpers.json"), dir.join("skull_names.json"), dir.join("pots_remake.json")]);
        assert!(files.len() > 20);
        let split: &str = "\"Deku Baba Nuts\": \"is_adult or Slingshot or Sticks or
    Bombs or Kokiri_Sword or can_use(Dins_Fire)\"";
        assert_eq!(adult_for_sword(split), vec!["Deku Baba Nuts".to_string()]);
        let tail: &str = "\"A\": \"Kokiri_Sword or Sticks
    or
    is_adult\", \"B\": \"is_adult or Sticks\", \"C\": \"Kokiri_Sword\"";
        assert_eq!(adult_for_sword(tail), vec!["A".to_string()]);
        let probe: &str = "\"region_name\": \"Deku Tree Slingshot Room\", \"A\": \"is_child and (Sticks or Slingshot)\",
    \"B\": \"child_only(Kokiri_Sword) or can_use(Boomerang) or (is_adult and can_use(Sticks))\",
    \"C\": \"Buy_Deku_Shield or Deku_Stick_Drop or has_projectile(child) or at('Deku Tree Slingshot Room', True)\",
    \"D\": \"(is_child and Sticks) or Boomerang\", \"E\": \"is_child and Nuts or Deku_Shield\",
    \"F\": \"Bombs or (is_adult and (Hookshot or Kokiri_Sword))\", \"G\": \"(is_child and (Bombs or (Nuts and Slingshot)))\"";
        assert_eq!(bare_child_gear(probe), vec!["D".to_string(), "E".to_string(), "F".to_string()]);
        let mut bad: Vec<String> = Vec::new();
        let mut bare: Vec<String> = Vec::new();
        let world_dir: PathBuf = dir.join("logic/World");
        for f in files {
            let name: String = f.file_name().unwrap().to_string_lossy().to_string();
            let text: String = std::fs::read_to_string(&f).unwrap();
            for k in adult_for_sword(&text) {
                if !KEPT_HELPERS.contains(&(name.as_str(), k.as_str())) {
                    bad.push(format!("{name}: {k}"));
                }
            }
            if f.starts_with(&world_dir) {
                for k in bare_child_gear(&text) {
                    if !KEPT_BARE.contains(&k.as_str()) {
                        bare.push(format!("{name}: {k}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(bare.is_empty(), "bare child gear: {bare:#?}");
    }

    const KEPT_HELPERS: [(&str, &str); 3] = [("LogicHelpers.json", "can_oi_with_item"), ("LogicHelpers.json", "can_leave_forest"), ("Lost Woods.json", "Sacred Forest Meadow")];
    const KEPT_BARE: [&str; 4] = [
        "Showed Mido Sword & Shield",
        "Spirit Temple GS After Sun Block Room",
        "Spirit Temple Map Chest",
        "Spirit Temple Sun Block Room Chest",
    ];
    const BARE_GEAR: [&str; 5] = ["Kokiri_Sword", "Sticks", "Slingshot", "Boomerang", "Deku_Shield"];
    const NOT_RULES: [&str; 7] = ["region_name", "scene", "dungeon", "hint", "alt_hint", "savewarp", "provides_time"];

    fn bare_child_gear(text: &str) -> Vec<String> {
        let parts: Vec<&str> = text.split('"').collect();
        assert_eq!(parts.len() % 2, 1);
        let mut out: Vec<String> = Vec::new();
        for i in (1..parts.len().saturating_sub(2)).step_by(2) {
            if parts[i + 1].trim() == ":" && !NOT_RULES.contains(&parts[i]) && has_bare_gear(parts[i + 2]) {
                out.push(parts[i].to_string());
            }
        }
        out
    }

    fn rule_tokens(r: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut cur: String = String::new();
        let mut quoted: bool = false;
        for c in r.chars() {
            if c == '\'' {
                quoted = !quoted;
            }
            if !quoted && (c.is_ascii_alphanumeric() || c == '_') {
                cur.push(c);
                continue;
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            if !quoted && (c == '(' || c == ')') {
                out.push(c.to_string());
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }

    fn has_bare_gear(r: &str) -> bool {
        let t: Vec<String> = rule_tokens(r);
        let mut stack: Vec<(bool, bool)> = vec![(false, false)];
        for (i, k) in t.iter().enumerate() {
            let top: (bool, bool) = *stack.last().unwrap();
            match k.as_str() {
                "(" => {
                    let call: bool = i > 0 && (t[i - 1] == "child_only" || t[i - 1] == "can_use");
                    let g: bool = top.1 || call;
                    stack.push((g, g));
                }
                ")" => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                "or" => stack.last_mut().unwrap().1 = top.0,
                "is_child" => {
                    if t.get(i + 1).is_some_and(|n| n == "and") {
                        stack.last_mut().unwrap().1 = true;
                    }
                }
                _ => {
                    if BARE_GEAR.contains(&k.as_str()) && !top.1 {
                        return true;
                    }
                }
            }
        }
        false
    }

    #[test]
    fn child_items_do_not_carry_an_adult_through_the_child_rules_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let glitch: (&str, &str) = ("glitch_equip_swap", "true");
        let off: World = world_with(&d, &[]).unwrap();
        let on: World = world_with(&d, &SWORD_ON).unwrap();
        let off_g: World = world_with(&d, &[glitch]).unwrap();
        let on_g: World = world_with(&d, &[SWORD_ON[0], glitch]).unwrap();
        let stick: &str = "Buy Deku Stick (1)";
        let rows: [(bool, &str, bool, &[&str], &[&str], bool); 12] = [
            (true, "Deku Tree Slingshot Room", false, &["Buy Deku Nut (5)"], &["Slingshot", "Boomerang", "Deku Shield"], false),
            (true, "Jabu Jabus Belly Past Big Octo", false, &[], &[stick, "Kokiri Sword"], false),
            (false, "Defeat Phantom Ganon from Phantom Ganon Boss Room", true, &["Bow", "Dins Fire"], &["Slingshot", "Kokiri Sword"], true),
            (false, "Hideout Break Room Pot 1", true, &["Dins Fire"], &["Boomerang", stick, "Kokiri Sword"], false),
            (false, "Bottom of the Well Freestanding Key", false, &["Progressive Scale", "Progressive Scale"], &[stick], false),
            (false, "Bottom of the Well GS Like Like Cage", false, &[], &["Boomerang"], false),
            (false, "Bottom of the Well Lens of Truth Chest", false, &[], &["Kokiri Sword"], false),
            (false, "Bottom of the Well GS West Inner Room", false, &[], &["Boomerang"], false),
            (false, "Bottom of the Well GS East Inner Room", false, &[], &["Boomerang"], false),
            (false, "Spirit Temple Child Early Torches Chest", false, &[], &[stick], false),
            (false, "Spirit Temple GS Metal Fence", false, &[], &["Boomerang", "Kokiri Sword", stick, "Slingshot"], false),
            (false, "Spirit Temple GS Lower Right Side Big Statue", false, &[], &[stick, "Kokiri Sword"], false),
        ];
        let mut bad: Vec<String> = Vec::new();
        for (exit, n, g, base, kid) in rows.iter().map(|r| (r.0, r.1, r.2, r.3, r.4)) {
            let (w_off, w_on): (&World, &World) = if g { (&off_g, &on_g) } else { (&off, &on) };
            let all: Vec<&str> = plus(base, kid);
            let at = |w: &World, a: Age, items: &[&str]| -> bool { if exit { exit_at(w, n, a, items) } else { rule_at(w, n, a, 0, items) } };
            note(&mut bad, &format!("{n}: adult, shuffle on"), at(w_on, Age::Adult, &all), false);
            note(&mut bad, &format!("{n}: adult, shuffle off"), at(w_off, Age::Adult, &all), true);
            note(&mut bad, &format!("{n}: child, shuffle on"), at(w_on, Age::Child, &all), true);
            note(&mut bad, &format!("{n}: child, shuffle off"), at(w_off, Age::Child, &all), true);
        }
        for (exit, n, g, base, lone) in rows.iter().map(|r| (r.0, r.1, r.2, r.3, r.5)) {
            let w: &World = if g { &off_g } else { &off };
            let got: bool = if exit { exit_at(w, n, Age::Adult, base) } else { rule_at(w, n, Age::Adult, 0, base) };
            note(&mut bad, &format!("{n}: adult with the base set only, shuffle off"), got, lone);
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn an_adult_sword_opens_big_octo_and_the_lens_of_truth_chest_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let octo: &str = "Jabu Jabus Belly Past Big Octo";
        let lens: &str = "Bottom of the Well Lens of Truth Chest";
        let mut bad: Vec<String> = Vec::new();
        note(&mut bad, &format!("{octo}: no sword"), exit_at(&w, octo, Age::Adult, &[]), false);
        note(&mut bad, &format!("{lens}: no sword"), rule_at(&w, lens, Age::Adult, 0, &[]), false);
        for sword in SWORDS {
            note(&mut bad, &format!("{octo}: {sword}"), exit_at(&w, octo, Age::Adult, &[sword]), true);
            note(&mut bad, &format!("{lens}: {sword}"), rule_at(&w, lens, Age::Adult, 0, &[sword]), true);
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn bombs_open_the_deku_tree_slingshot_room_for_an_adult_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let n: &str = "Deku Tree Slingshot Room";
        assert!(!exit_at(&w, n, Age::Adult, &[]));
        assert!(exit_at(&w, n, Age::Adult, &["Bomb Bag"]));
    }

    #[test]
    fn an_adult_weapon_or_dins_fire_opens_the_deku_tree_slingshot_room_whether_or_not_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let n: &str = "Deku Tree Slingshot Room";
        let cases: [(Age, &[&str], bool); 7] = [
            (Age::Adult, &[], false),
            (Age::Adult, &["Bow"], true),
            (Age::Adult, &["Progressive Hookshot"], true),
            (Age::Adult, &["Megaton Hammer"], true),
            (Age::Adult, &["Dins Fire", "Magic Meter"], true),
            (Age::Adult, &["Bomb Bag"], true),
            (Age::Child, &["Dins Fire", "Magic Meter"], false),
        ];
        let mut bad: Vec<String> = Vec::new();
        for (a, items, want) in cases {
            note(&mut bad, &format!("{a:?} {items:?}"), exit_at(&w, n, a, items), want);
        }
        let off: World = world_with(&d, &[]).unwrap();
        let arms: [&[&str]; 4] = [&["Bow"], &["Progressive Hookshot"], &["Megaton Hammer"], &["Dins Fire", "Magic Meter"]];
        for items in arms {
            note(&mut bad, &format!("Adult {items:?}, shuffle off"), exit_at(&off, n, Age::Adult, items), true);
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn an_adult_with_no_items_passes_the_sacred_forest_meadow_moblins_whether_or_not_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let on: World = world_with(&d, &SWORD_ON).unwrap();
        let off: World = world_with(&d, &[]).unwrap();
        let e: &str = "SFM Entryway";
        let n: &str = "Sacred Forest Meadow";
        let mut bad: Vec<String> = Vec::new();
        note(&mut bad, "adult, no items, shuffle on", exit_from(&on, e, n, Age::Adult, &[]), true);
        note(&mut bad, "adult, no items, shuffle off", exit_from(&off, e, n, Age::Adult, &[]), true);
        note(&mut bad, "child, no items, shuffle on", exit_from(&on, e, n, Age::Child, &[]), false);
        note(&mut bad, "child, Kokiri Sword, shuffle on", exit_from(&on, e, n, Age::Child, &["Kokiri Sword"]), true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn adult_for_sword(text: &str) -> Vec<String> {
        let parts: Vec<&str> = text.split('"').collect();
        assert_eq!(parts.len() % 2, 1);
        let mut out: Vec<String> = Vec::new();
        for i in (3..parts.len()).step_by(2) {
            let r: String = parts[i].split_whitespace().collect::<Vec<&str>>().join(" ");
            if r.contains("Kokiri_Sword") && (r.contains("is_adult or") || r.contains("or is_adult")) {
                out.push(parts[i - 2].to_string());
            }
        }
        out
    }

    #[test]
    fn six_dungeon_rooms_need_an_adult_weapon_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for n in ["Shadow Temple Hover Boots Chest", "Shadow Temple Map Chest", "Spirit Temple Mirror Shield Chest"] {
            note(&mut bad, &format!("{n} no weapon"), rule_at(&w, n, Age::Adult, 0, &[]), false);
            for arm in ["Megaton Hammer", "Biggoron Sword"] {
                note(&mut bad, &format!("{n} {arm}"), rule_at(&w, n, Age::Adult, 0, &[arm]), true);
            }
        }
        let forest: [&str; 4] = ["Progressive Strength Upgrade", "Small Key (Forest Temple)", "Small Key (Forest Temple)", "Small Key (Forest Temple)"];
        let water: [&str; 1] = ["Progressive Hookshot"];
        let mut fire: Vec<&str> = vec!["Small Key (Fire Temple)"; 8];
        fire.push("Progressive Strength Upgrade");
        let exits: [(&str, &[&str]); 3] = [("Forest Temple Bow Region", &forest), ("Water Temple Dark Link Region", &water), ("Fire Temple Upper", &fire)];
        for (to, base) in exits {
            note(&mut bad, &format!("{to} no weapon"), exit_at(&w, to, Age::Adult, base), false);
            for arm in ["Megaton Hammer", "Biggoron Sword"] {
                note(&mut bad, &format!("{to} {arm}"), exit_at(&w, to, Age::Adult, &plus(base, &[arm])), true);
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn twinrova_falls_to_the_biggoron_sword_and_not_to_the_hammer_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let n: &str = "Defeat Twinrova from Twinrova Boss Room";
        let mut bad: Vec<String> = Vec::new();
        note(&mut bad, "Megaton Hammer", rule_at(&w, n, Age::Adult, 0, &["Mirror Shield", "Megaton Hammer"]), false);
        note(&mut bad, "Biggoron Sword", rule_at(&w, n, Age::Adult, 0, &["Mirror Shield", "Biggoron Sword"]), true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_skulltula_above_impas_house_needs_the_hookshot_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let n: &str = "Kak GS Above Impas House";
        let base: [&str; 2] = ["Ocarina", "Suns Song"];
        let mut bad: Vec<String> = Vec::new();
        note(&mut bad, "no weapon", rule_at(&w, n, Age::Adult, crate::rules::DAMPE, &base), false);
        // The token sits on the roof: the Hookshot fetches it (rule of 2026-12-14).
        for arm in ["Bow", "Bomb Bag"] {
            note(&mut bad, arm, rule_at(&w, n, Age::Adult, crate::rules::DAMPE, &plus(&base, &[arm])), false);
        }
        note(&mut bad, "Hookshot", rule_at(&w, n, Age::Adult, crate::rules::DAMPE, &plus(&base, &["Progressive Hookshot"])), true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    const SONG_OF_TIME: [&str; 2] = ["Ocarina", "Song of Time"];
    const FIGHT_ROWS: [(&str, &str, u8, &[&str], &str, &[&str]); 12] = [
        ("", "Gerudo Training Ground Before Heavy Block Chest", 0, &[], "Bomb Bag", &[]),
        ("", "Gerudo Training Ground Heavy Block Second Chest", 0, &[], "Bomb Bag", &[]),
        ("", "Gerudo Training Ground Heavy Block Fourth Chest", 0, &[], "Bomb Bag", &[]),
        ("", "Water Temple GS Above Torches Room Bombable Wall", 0, &[], "Bomb Bag", &[]),
        ("", "Water Temple GS On Wall Basements River", 0, &[], "Bomb Bag", &[]),
        ("", "Shadow Temple GS Invisible Blades Room", 0, &[], "Bomb Bag", &[]),
        ("", "Shadow Temple GS Scarecrow Ledge Near Ship", 0, &[], "Bomb Bag", &[]),
        ("", "Spirit Temple GS Boulder Room", 0, &SONG_OF_TIME, "Bomb Bag", &[]),
        ("logic_adult_kokiri_gs_hovers", "KF GS House of Twins", crate::rules::DAMPE, &["Hover Boots"], "Megaton Hammer", &["Bomb Bag"]),
        ("logic_adult_kokiri_gs_nothing", "KF GS House of Twins", crate::rules::DAMPE, &[], "Megaton Hammer", &["Bomb Bag"]),
        ("logic_domain_gs", "ZD GS Frozen Waterfall", 0, &[], "Megaton Hammer", &["Bomb Bag"]),
        ("", "ZD GS Frozen Waterfall", 0, &["Magic Meter"], "Master Sword", &["Megaton Hammer", "Bomb Bag"]),
    ];

    #[test]
    fn fight_rooms_and_adult_skulltulas_need_an_adult_weapon_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let mut bad: Vec<String> = Vec::new();
        for trick in ["", "logic_adult_kokiri_gs_hovers", "logic_adult_kokiri_gs_nothing", "logic_domain_gs"] {
            let mut on_over: Vec<(&str, &str)> = SWORD_ON.to_vec();
            let mut off_over: Vec<(&str, &str)> = Vec::new();
            if !trick.is_empty() {
                on_over.push((trick, "true"));
                off_over.push((trick, "true"));
            }
            let on: World = world_with(&d, &on_over).unwrap();
            let off: World = world_with(&d, &off_over).unwrap();
            for (t, n, tod, base, arm, short) in FIGHT_ROWS.iter().filter(|r| r.0 == trick) {
                let what: String = format!("{n} [{t}] {base:?}");
                note(&mut bad, &format!("{what} off"), rule_at(&off, n, Age::Adult, *tod, base), true);
                note(&mut bad, &format!("{what} on, no weapon"), rule_at(&on, n, Age::Adult, *tod, base), false);
                note(&mut bad, &format!("{what} on, {arm}"), rule_at(&on, n, Age::Adult, *tod, &plus(base, &[arm])), true);
                for s in short.iter() {
                    note(&mut bad, &format!("{what} on, {s}"), rule_at(&on, n, Age::Adult, *tod, &plus(base, &[s])), false);
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_hookshot_takes_the_adult_kokiri_and_domain_skulltulas_with_no_weapon_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let hook: [&str; 1] = ["Progressive Hookshot"];
        assert!(rule_at(&w, "KF GS House of Twins", Age::Adult, crate::rules::DAMPE, &hook));
        assert!(rule_at(&w, "ZD GS Frozen Waterfall", Age::Adult, 0, &hook));
    }

    #[test]
    fn the_shuffled_fortress_top_floor_skulltula_needs_the_bow_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SKULLS_ON).unwrap();
        let n: &str = "GF GS Top Floor";
        let mut bad: Vec<String> = Vec::new();
        note(&mut bad, "card only", rule_at(&w, n, Age::Adult, crate::rules::DAMPE, &["Gerudo Membership Card"]), false);
        note(&mut bad, "card and Bow", rule_at(&w, n, Age::Adult, crate::rules::DAMPE, &["Gerudo Membership Card", "Bow"]), true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_weapon_rooms_stay_shut_without_an_adult_sword_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let mut bad: Vec<String> = Vec::new();
        let (none, _): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &SWORDS, &[], &WEAPON_GATED);
        note_all(&mut bad, "no sword", &WEAPON_GATED, &none, false);
        let (big, _): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &SWORDS, &["Biggoron Sword"], &WEAPON_GATED);
        note_all(&mut bad, "Biggoron Sword", &WEAPON_GATED, &big, true);
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_vanilla_world_is_won_while_the_master_sword_is_not_shuffled() {
        let d: Data = Data::load().unwrap();
        let (_, won): (Vec<bool>, bool) = reach(&d, &[], &[], &[], &[]);
        assert!(won);
    }

    #[test]
    fn the_vanilla_world_is_won_with_the_master_sword_on_its_pedestal_when_it_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &SWORD_ON).unwrap();
        let p: Placement = vanilla_place(&w, &d).unwrap();
        assert_eq!(p.get(w.loc("ToT Master Sword").unwrap()), w.item("Master Sword"));
        let (_, won): (Vec<bool>, bool) = reach(&d, &SWORD_ON, &[], &[], &[]);
        assert!(won);
    }

    #[test]
    fn the_vanilla_world_is_won_on_an_adult_start_with_the_master_sword_on_its_pedestal_when_it_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let over: [(&str, &str); 4] = [(crate::master_sword::SETTING, "true"), ("starting_age", "adult"), ("skip_reward_from_rauru", "free"), ("open_door_of_time", "open")];
        let w: World = world_with(&d, &over).unwrap();
        let p: Placement = vanilla_place(&w, &d).unwrap();
        assert_eq!(p.get(w.loc("ToT Master Sword").unwrap()), w.item("Master Sword"));
        let (_, won): (Vec<bool>, bool) = reach(&d, &over, &[], &[], &[]);
        assert!(won);
    }

    #[test]
    fn no_rule_depends_on_an_adult_sword_while_the_master_sword_is_not_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = world(&d).unwrap();
        for n in ["Master Sword", "Biggoron Sword"] {
            let i: ItemId = w.item(n).unwrap();
            let locs: Vec<&str> = w.locs.iter().filter(|l| l.rule.deps.contains(&i)).map(|l| l.name.as_str()).collect();
            let exits: Vec<&str> = w.exits.iter().filter(|x| x.rule.deps.contains(&i)).map(|x| x.name.as_str()).collect();
            assert!(locs.is_empty(), "{n} {locs:?}");
            assert!(exits.is_empty(), "{n} {exits:?}");
        }
    }

    #[test]
    fn the_logic_item_count_stays_put_while_the_master_sword_is_not_shuffled() {
        let d: Data = Data::load().unwrap();
        for (over, n) in ITEM_COUNTS {
            let w: World = world_with(&d, over).unwrap();
            assert_eq!(w.items.names.len(), n, "{over:?}");
        }
    }

    #[test]
    fn an_adult_with_no_items_passes_every_combat_helper_while_the_master_sword_is_not_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &[], &PROBED);
        for h in COMBAT {
            assert!(passes(&w, h, Age::Adult, &[]), "{h}");
        }
    }

    #[test]
    fn an_adult_with_no_items_fails_every_combat_helper_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &SWORD_ON, &PROBED);
        for h in COMBAT {
            assert!(!passes(&w, h, Age::Adult, &[]), "{h}");
        }
    }

    #[test]
    fn child_gear_does_not_arm_an_adult_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &SWORD_ON, &PROBED);
        for h in ["can_finish_boss", "can_jumpslash", "can_kill_stalfos", "can_kill_keese", "can_stun_deku"] {
            assert!(!passes(&w, h, Age::Adult, &CHILD_GEAR), "{h}");
        }
    }

    #[test]
    fn the_master_sword_or_the_biggoron_sword_arms_an_adult_and_the_giants_knife_finishes_no_boss() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &SWORD_ON, &PROBED);
        for sword in ["Master Sword", "Biggoron Sword"] {
            for h in COMBAT {
                assert!(passes(&w, h, Age::Adult, &[sword]), "{sword} {h}");
            }
        }
        assert!(!passes(&w, "can_finish_boss", Age::Adult, &["Giants Knife"]));
    }

    #[test]
    fn the_hammer_and_the_bow_arm_an_adult_only_for_what_they_can_do_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &SWORD_ON, &PROBED);
        for h in ["can_jumpslash", "can_kill_stalfos", "can_kill_redead", "can_mow_the_lawn"] {
            assert!(passes(&w, h, Age::Adult, &["Megaton Hammer"]), "{h}");
        }
        assert!(!passes(&w, "can_finish_boss", Age::Adult, &["Megaton Hammer"]));
        for h in ["can_kill_keese", "can_kill_skulltula"] {
            assert!(passes(&w, h, Age::Adult, &["Bow"]), "{h}");
        }
        assert!(!passes(&w, "can_kill_stalfos", Age::Adult, &["Bow"]));
    }

    #[test]
    fn a_child_with_the_kokiri_sword_still_fights_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let w: World = probe_world(&d, &SWORD_ON, &PROBED);
        for h in ["can_finish_boss", "can_jumpslash", "can_kill_stalfos"] {
            assert!(passes(&w, h, Age::Child, &["Kokiri Sword"]), "{h}");
        }
    }

    #[test]
    fn the_armed_helpers_follow_the_adult_sword_only_when_the_master_sword_is_shuffled() {
        let d: Data = Data::load().unwrap();
        let off: World = probe_world(&d, &[], &ARMED);
        let on: World = probe_world(&d, &SWORD_ON, &ARMED);
        for h in ARMED {
            assert!(passes(&off, h, Age::Adult, &[]), "off {h}");
            assert!(!passes(&on, h, Age::Adult, &[]), "on {h}");
            for sword in ["Master Sword", "Biggoron Sword"] {
                assert!(passes(&on, h, Age::Adult, &[sword]), "{sword} {h}");
            }
        }
    }
}
