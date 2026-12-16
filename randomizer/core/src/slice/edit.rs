use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::{Path as P, PathBuf as PB};

use crate::TITLE_ID;
use crate::byml::Byml;
use crate::dungeon_credit::KEY_DUNGEONS;
use crate::flow_locations::{self, Choice, Opts as FlowOpts, Stage};
use crate::error::{Error as E, Res};
use crate::modpack::{Host, Pack};
use crate::pickup_persist::Extra;
use crate::placement::banc_files;
use crate::progressive::{stage as stage_upgrades, Size};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::settings::seed::SeedFile;
use crate::slice::support::Songs;
use crate::special;
use crate::slice::banc::fingerprint;
use crate::slice::data::Data;
use crate::slice::flow_wrap::{grants as wrap_grants, wraps as flow_wraps};
use crate::slice::pickups as pu;
use crate::slice::support::plan;
use crate::zs;

pub use crate::slice::banc_edit::{Edited, edit_file, edit_file_with};
pub use crate::slice::chest_targets::{Target, is_sale};
pub(crate) use crate::slice::chest_targets::targets_with;
#[cfg(test)]
pub(crate) use crate::slice::chest_targets::{actors_for, targets};
pub(crate) use crate::slice::build_report::{coop_word, describe, lines};
#[cfg(test)]
pub(crate) use crate::slice::build_report::coords;

pub const MARGIN: u32 = 0x400;
pub const LISTED: usize = 10;


#[derive(Debug, Clone, PartialEq)]
pub struct ChestLine {
    pub name: String,
    pub area: String,
    pub pos: Vec<f32>,
    pub old_item: String,
    pub new_item: String,
    pub old_actor: String,
    pub new_actor: String,
    pub copies: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCounts {
    pub placed: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub left_vanilla: usize,
    pub files: usize,
    pub grown: usize,
    pub flows: usize,
}

#[derive(Debug, Clone)]
pub struct Built {
    pub root: PB,
    pub counts: BuildCounts,
    pub chests: Vec<ChestLine>,
    pub report: String,
}

pub fn build(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str) -> Res<Built> {
    build_for(seed, romfs, load, mod_name, Host::Eden)
}

pub fn given_at_start(i: &crate::slice::data::Item) -> bool {
    (i.actor.is_some() || !i.tiers.is_empty()) && i.dungeon.is_none()
}

/// The item actors the skipped story would have handed out at `locs`: the placed item, or the
/// vanilla one when the location is not shuffled. Each must have an actor the pouch can take.
/// A progressive item given more than once steps through its tiers, so two ocarinas become the
/// fairy one and the Ocarina of Time.
pub fn skipped_items(d: &Data, seed: &SeedFile, locs: &[&str], bag: crate::bombchu_bag::Bag) -> Res<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut given: BM<String, usize> = BM::new();
    for loc in locs {
        let l = d.flow.by_name(loc).ok_or_else(|| E::Msg(format!("{loc} is not in the flow location list")))?;
        let Some(name) = seed.placements.get(*loc) else {
            out.push(l.item.clone().ok_or_else(|| E::Msg(format!("{loc} has no vanilla item actor")))?);
            continue;
        };
        let i = d.item(name).ok_or_else(|| E::Msg(format!("{loc} holds {name}, which is not an item")))?;
        // Another player's item goes to them (crate::ap::checks::given), not into this pouch.
        if crate::ap::item::foreign_actor(d, name).is_some() {
            continue;
        }
        if !given_at_start(i) {
            return Err(E::Msg(format!("{loc} holds {name}, which cannot be given when a new game starts")));
        }
        let k: usize = *given.get(name).unwrap_or(&0);
        let actor: Option<String> = if i.tiers.is_empty() { i.actor.clone() } else { i.tiers.get(k).cloned() };
        let actor: String = actor.ok_or_else(|| E::Msg(format!("{loc} holds {name}, which cannot be given when a new game starts")))?;
        // The Master Sword's item actor is a pickup built for the world (crate::master_sword::item);
        // the new game puts the sword itself in the pouch.
        let actor: String = if actor == crate::master_sword::item::ACTOR { crate::master_sword::SWORD.to_string() } else { actor };
        given.insert(name.clone(), k + 1);
        out.push(actor);
    }
    // Ammo whose bag the new game does not give turns into 10 rupees, like a chest or an NPC give
    // to a player without the bag (crate::progressive::NO_BAG): two Blue Rupees.
    let have: Vec<String> = out.clone();
    let mut kept: Vec<String> = Vec::new();
    for a in out {
        match crate::progressive::bags_of(&a, bag) {
            Some(bags) if !bags.iter().any(|b| have.iter().any(|x| x == b)) => {
                kept.push(crate::progressive::NO_BAG.to_string());
                kept.push(crate::progressive::NO_BAG.to_string());
            }
            _ => kept.push(a),
        }
    }
    Ok(kept)
}

/// The story state a plan writes at new game. The Door of Time is not driven this way: moving
/// its quest past Zelda's escape would turn the Ocarina of Time into a starting item, so the
/// door keeps its logic edits instead. Zora's Fountain is crate::open_world's (flag list default
/// plus flow guards), so start_state::fountain is not used here.
pub fn start_state(d: &Data, seed: &SeedFile, p: &crate::slice::support::Plan) -> Res<crate::start_state::Ops> {
    let mut ops: crate::start_state::Ops = crate::start_state::Ops::default();
    let given: Vec<String> = skipped_items(d, seed, &skipped_locations(p), p.bag)?;
    let adult: bool = p.age == crate::start_age::Age::Adult;
    let found: bool = given.iter().any(|g| g == crate::master_sword::SWORD);
    // A rolled start sends the adult to his own place instead of the temple.
    let home: (&str, &str) = match crate::spawn::Roll::from_map(&seed.spawns)? {
        Some(r) if adult => r.start(true)?,
        _ => crate::qol::navi_return::HOME_ADULT,
    };
    let age_ops: Option<crate::start_state::Ops> = match (p.gates.zelda, adult) {
        (true, true) => Some(crate::start_age::ops(&[], p.master_sword, found, home)),
        (false, true) => Some(crate::start_age::ops(&given, p.master_sword, found, home)),
        _ => None,
    };
    if p.gates.zelda {
        ops.extend(crate::start_state::kakariko(&given));
    }
    if p.intro {
        ops.extend(crate::start_state::first_visit());
    }
    // Always: the Kokiri intro, the first field owl and the clock gates.
    ops.extend(crate::open_world::zelda::new_game(!p.gates.zelda));
    if p.gates.forest == crate::slice::support::Forest::Open {
        ops.extend(crate::story_skip::deku());
    }
    if p.story {
        ops.extend(crate::story_skip::start());
    }
    ops.extend(crate::key_log::start_ops());
    if let Some(a) = age_ops {
        ops.extend(a);
    }
    let seen: crate::start_state::Ops = crate::start_state::visits(&ops);
    ops.extend(seen);
    Ok(ops)
}

/// The locations whose items a plan gives at new game instead of in the world.
pub fn skipped_locations(p: &crate::slice::support::Plan) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = if p.gates.zelda { crate::start_state::KAKARIKO_LOCATIONS.to_vec() } else { Vec::new() };
    if p.age == crate::start_age::Age::Adult {
        out.push(crate::story_skip::RAURU_LOC);
    }
    out
}

pub fn build_for(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host) -> Res<Built> {
    build_for_with(seed, romfs, load, mod_name, host, None)
}

pub fn build_for_with(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, hook: Option<&mut Hook>) -> Res<Built> {
    let root: PB = Pack::root_for(load, TITLE_ID, mod_name, host)?;
    crate::modpack::finish(&root, build_for_held(seed, romfs, load, mod_name, host, hook))
}

fn build_for_held(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, hook: Option<&mut Hook>) -> Res<Built> {
    // The race hash is the checksum of the seed as it was generated, before the build's own passes.
    let race: Option<SeedFile> = crate::race::is_race(seed).then(|| seed.clone());
    crate::open_world::trade_shuffle::refuse_old(&seed.settings_string)?;
    let _rings: crate::key_rings::Scope = crate::key_rings::enter(seed);
    let (seed, cold): (SeedFile, Vec<crate::frost::Trap>) = crate::frost::prepare(&crate::key_rings::prepare(&crate::giver_test::counted(seed)))?;
    let seed: SeedFile = crate::key_rings::prepare(&seed);
    let b: Built = crate::slice::seed_packs::build_held(&seed, romfs, load, mod_name, host, hook)?;
    let b: Built = crate::slice::silver_box::after(&seed, romfs, b)?;
    let b: Built = crate::slice::silver_gems::after(&seed, romfs, b)?;
    let b: Built = crate::shelf::seed::after(&seed, romfs, load, mod_name, host, b)?;
    let b: Built = crate::prize_text::show::after(&seed, romfs, load, mod_name, host, b)?;
    let b: Built = crate::frost::after(&cold, &seed.seed, romfs, load, mod_name, host, b)?;
    let b: Built = crate::giver_test::story::after(&seed, romfs, load, mod_name, host, b)?;
    let b: Built = crate::giver_test::scrub::after(&seed, romfs, load, mod_name, host, b)?;
    let b: Built = crate::giver_test::spots::after(&seed, romfs, load, mod_name, host, b)?;
    let sp: crate::slice::support::Plan = crate::slice::support::plan(&seed.settings()?.settings)?;
    let mut b: Built = crate::full_wallet::after(sp.full_wallet, sp.child_wallet, romfs, load, mod_name, host, b)?;
    if let Some(full) = &race {
        b.report = crate::race::build_report(&b.root, full);
        b.chests.clear();
    }
    Ok(b)
}

fn child_rows(raw: &[u8], kids: &[(String, String)]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    crate::progressive::add_children(&mut y, kids);
    y.write()
}

fn merge_kids(rf: &mut Romfs, outs: &mut Vec<crate::staging::Out>, kids: &[(String, String)]) -> Res<bool> {
    if !outs.iter().any(|o| o.path == crate::progressive::ANALYZED_TABLE) {
        return Ok(false);
    }
    crate::dungeon_grant::merge(rf, outs, crate::progressive::ANALYZED_TABLE, |raw| child_rows(raw, kids))?;
    Ok(true)
}

pub type Hook<'a> = dyn FnMut(&mut Romfs, &P, &mut Vec<crate::staging::Out>) -> Res<()> + 'a;

pub fn build_with(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, extra: &Extra) -> Res<Built> {
    build_data(Data::load()?, seed, romfs, load, mod_name, host, extra, None)
}

/// The plan a build works from, with Navi's trips home moved to the seed's rolled start, and
/// that roll.
pub fn build_plan(s: &crate::settings::Settings, seed: &SeedFile) -> Res<(crate::slice::support::Plan, Option<crate::spawn::Roll>)> {
    let mut p: crate::slice::support::Plan = plan(s)?;
    let spawn: Option<crate::spawn::Roll> = crate::spawn::Roll::from_map(&seed.spawns)?;
    if p.spawn != spawn.is_some() {
        return Err(E::Format("this seed's start location does not match its settings, generate it again with this build"));
    }
    if let Some(r) = &spawn {
        p.qol.homes = r.homes()?;
    }
    Ok((p, spawn))
}

#[allow(clippy::too_many_arguments)]
pub fn build_data(d: Data, seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, extra: &Extra, hook: Option<&mut Hook>) -> Res<Built> {
    let root: PB = Pack::root_for(load, TITLE_ID, mod_name, host)?;
    crate::modpack::finish(&root, build_data_held(d, seed, romfs, load, mod_name, host, extra, hook))
}

#[allow(clippy::too_many_arguments)]
pub fn build_data_held(d: Data, seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, extra: &Extra, mut hook: Option<&mut Hook>) -> Res<Built> {
    let loaded = seed.settings()?;
    let p = plan(&loaded.settings)?;
    let d: Data = crate::slice::treasure::with(d, p.treasure);
    if crate::ganon_trials::unsettled(&loaded.settings) {
        return Err(E::Msg(crate::ganon_trials::UNSETTLED.to_string()));
    }
    let (p, spawn): (crate::slice::support::Plan, Option<crate::spawn::Roll>) = build_plan(&loaded.settings, seed)?;
    if p.age == crate::start_age::Age::Unsettled {
        return Err(E::Msg(format!("this seed's {} is still random, generate the seed again to settle it", crate::start_age::SETTING)));
    }
    let d: Data = crate::bombchu_bag::pool::with(crate::slice::treasure::with(d, p.treasure), p.bag);
    let d: Data = crate::slice::tcg_keys::with(d, p.tcg_keys);
    let d: Data = crate::child_wallet::with(d, p.child_wallet);
    let mut rf: Romfs = Romfs::open(romfs)?;
    let have: String = fingerprint(&rf, &d.scan.files)?;
    if have != seed.game {
        return Err(E::Msg(format!(
            "this seed was made for the game {} but the folder {} is {}",
            seed.game,
            romfs.display(),
            have
        )));
    }
    let roam: bool = p.keys_roam() || crate::key_rings::active();
    let gift_keys: Vec<crate::gift_keys::Gift> = crate::gift_keys::gifts(&d, seed)?;
    let key_cs: Vec<crate::dungeon_credit::gets::KeyCredit> = crate::dungeon_credit::gets::key_credits(&d, seed);
    // Dungeon items at NPCs with their own events, sale offers, story chests and the Treasure
    // Chest Game prize credit their dungeon after the get.
    let mut flow_cs: Vec<crate::dungeon_credit::gets::LocCredit> = Vec::new();
    let mut wrapped_chests: BS<u64> = BS::new();
    let mut chest_cs: Vec<crate::dungeon_credit::gets::LocCredit> = Vec::new();
    for (loc, item) in &seed.placements {
        let Some(i) = d.item(item) else { continue };
        let Some((k, dg)) = crate::gift_keys::credited(i) else { continue };
        let whole: bool = k != crate::gift_keys::Item::Small || crate::key_rings::amount(dg) == 1;
        if (k == crate::gift_keys::Item::Small && !roam && !crate::dungeon_credit::away(&d, loc, dg)) || (whole && d.vanilla_of(loc) == Some(item.as_str())) || crate::gift_keys::spot(&d, loc) || crate::shops::is_loc(loc) {
            continue;
        }
        let c = crate::dungeon_credit::gets::LocCredit { loc: loc.clone(), item: k, dungeon: dg };
        if d.flow.by_name(loc).is_some() {
            flow_cs.push(c);
        } else if d.cat.by_name(loc).is_some_and(|l| l.kind == "chest" && (loc == crate::slice::treasure::LOC || l.refs.iter().any(|r| d.events.keep.contains(&r.hash)))) {
            wrapped_chests.extend(d.cat.by_name(loc).iter().flat_map(|l| l.refs.iter().map(|r| r.hash)));
            chest_cs.push(c);
        }
    }
    let mut keys: Vec<&'static str> = if roam { KEY_DUNGEONS.to_vec() } else { crate::dungeon_credit::away_dungeons(&d, seed) };
    let sent: Vec<(crate::gift_keys::Item, &'static str)> = crate::slice::data::extra_dungeon_items();
    for k in crate::gift_keys::small_dungeons(&gift_keys).into_iter().chain(sent.iter().filter(|(i, _)| *i == crate::gift_keys::Item::Small).map(|(_, d)| *d)) {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    let order: crate::slice::tier_order::Verdict = crate::slice::tier_order::fixed_actors(&d, seed)?;
    let (ts, same, mut flows): (Vec<Target>, usize, Vec<Choice>) = targets_with(&d, seed, roam, &order.assign, extra)?;
    let colors: crate::key_colors::Colors = crate::key_colors::Colors::new(&p.keys);
    for c in flows.iter_mut() {
        if let Some(a) = crate::key_colors::place::given(&d, seed, colors, &c.location, &c.item) {
            c.item = a;
        }
    }
    let mut key_chests: crate::key_colors::place::Wrapped = BM::new();
    for c in &chest_cs {
        if let (Some(k), Some(l)) = (crate::key_colors::place::pack_of(c.item, c.dungeon), d.cat.by_name(&c.loc)) {
            key_chests.extend(l.refs.iter().map(|r| (r.hash, k)));
        }
    }
    let skull_drops: Vec<crate::slice::skull_edit::Drop> = crate::slice::skull_edit::drops_with(&d, seed, &order.assign)?;
    crate::slice::skull_kit::check(&mut rf, &skull_drops, extra)?;
    let kit_pool: &Extra = extra;
    crate::slice::swap_guard::check(&mut rf, &d, &ts, extra)?;
    let gr: crate::dungeon_grant::Grants = crate::slice::dungeon_items::grants(&d, seed, &p)?;
    let silver: BM<u64, &'static str> = crate::slice::silver::grants(&d, seed)?;
    let mut passes: crate::slice::map_passes::State = crate::slice::map_passes::State::new(&silver, &gr, &skull_drops);
    passes.day = p.day_skulls;
    passes.souls = crate::boss_souls::chest::grants(&d, seed)?;
    if p.triforce.is_some() {
        passes.triforce = crate::triforce::chests(&d, seed)?;
    }
    passes.qol = p.qol;
    let mut edits: Vec<Edited> = Vec::new();
    let size_ctx: crate::chest_size::Ctx = crate::chest_size::Ctx { chus: p.chus, owned: p.start.owned.clone() };
    let sizes: BM<u64, crate::chest_size::Want> = if p.chest_sizes { crate::chest_size::wanted(&d, seed, &size_ctx, crate::slice::dungeon_items::credited(p.keys.map)) } else { BM::new() };
    let small_hearts: BS<u64> = if p.chest_sizes { crate::chest_size::small_hearts(&d, seed, &size_ctx, crate::slice::dungeon_items::credited(p.keys.map)) } else { BS::new() };
    let moves: crate::chest_size::Moves = if sizes.is_empty() { crate::chest_size::Moves::default() } else { crate::chest_size::moves(&crate::chest_size::scan(&mut rf, &sizes)?, &sizes) };
    let mut resized_n: usize = 0;
    let lifts: BM<String, f32> = {
        let info: crate::byml::Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO)?;
        ts.iter().filter(|t| extra.has(&t.new_actor)).filter_map(|t| crate::pickup_pack::lift::placed(&info, &t.new_actor).map(|l| (t.new_actor.clone(), l))).collect()
    };
    for f in banc_files(&rf)? {
        let vanilla: Vec<u8> = rf.read_zs(&f)?;
        let resized: Option<Vec<u8>> = crate::chest_size::resize(&vanilla, &f, &sizes, &moves)?.map(|(b, n)| {
            resized_n += n;
            b
        });
        let resized: Option<Vec<u8>> = if seed.placements.contains_key(crate::flow_extra::sun::LOC) && f == crate::flow_extra::sun::MAP {
            Some(crate::flow_extra::sun::hide(resized.as_deref().unwrap_or(&vanilla))?)
        } else if p.master_sword && f == crate::master_sword::PEDESTAL_MAP {
            Some(crate::master_sword::hide(resized.as_deref().unwrap_or(&vanilla))?)
        } else if p.qol.one_race && f == crate::qol::dampe_race::GRAVE {
            Some(crate::qol::dampe_race::place(resized.as_deref().unwrap_or(&vanilla))?)
        } else {
            resized
        };
        let raw: &[u8] = resized.as_deref().unwrap_or(&vanilla);
        let e: Option<Edited> = edit_file_with(&f, raw, &ts, roam, &small_hearts, &lifts, &wrapped_chests, p.bag)?;
        let e: Option<Edited> = match (e, &resized) {
            (Some(mut e), Some(_)) => {
                e.old_len = vanilla.len();
                Some(e)
            }
            (None, Some(b)) => Some(Edited {
                file: f.clone(),
                old_len: vanilla.len(),
                bytes: b.clone(),
                hits: Vec::new(),
                used: Vec::new(),
                hearts: Vec::new(),
                wraps: Vec::new(),
                touched: Vec::new(),
            }),
            (e, None) => e,
        };
        if let Some(e) = crate::slice::map_passes::run(&f, raw, e, &mut passes)? {
            edits.push(e);
        }
    }
    crate::slice::map_passes::finish(&passes)?;
    let pot_ts: Vec<crate::pot_slice::targets::Give> = crate::pot_slice::targets::targets_with(&d, seed, &order.assign)?;
    let twins: crate::pot_slice::twin::Plan = crate::pot_slice::apply::apply_with(&mut rf, &d, &pot_ts, &mut edits, extra)?.plan;
    let foes: crate::enemy_insanity::give::Plan = crate::enemy_insanity::give::apply(&mut rf, &crate::enemy_insanity::credit::items(&d, seed, &order.assign)?, &mut edits, extra)?;
    let mut scrub_jobs: Vec<crate::scrubs_b::Job> = crate::scrubs_b::jobs(&d, seed)?;
    for j in scrub_jobs.iter_mut() {
        if let Some(a) = crate::key_colors::place::given(&d, seed, colors, &j.scrub.location, &j.sale.actor) {
            j.sale.actor = a;
        }
    }
    crate::scrubs_b::stage_banc(&mut rf, &scrub_jobs, &mut edits)?;
    let gate_notes: Vec<String> = crate::entr::build::apply(&mut rf, seed, &mut edits)?;
    let bosses: Option<crate::boss_shuffle::Pairing> = crate::boss_shuffle::Pairing::from_map(&seed.entrances)?;
    if let Some(b) = &bosses {
        crate::boss_shuffle::apply_maps(&mut rf, b, &mut edits)?;
    }
    let grottos: Option<crate::grotto_shuffle::Pairing> = crate::grotto_shuffle::Pairing::from_map(&seed.entrances)?;
    if let Some(g) = grottos.as_ref().filter(|g| g.moved()) {
        crate::grotto_shuffle::apply_maps(&mut rf, g, &mut edits)?;
    }
    for (i, t) in ts.iter().enumerate() {
        let got: Vec<&str> = edits
            .iter()
            .filter(|e| e.hits.iter().any(|(j, _)| *j == i))
            .map(|e| e.file.as_str())
            .collect();
        for f in &t.files {
            if !got.contains(&f.as_str()) {
                return Err(E::Msg(format!("{} was not found in {f}, the game files differ", t.name)));
            }
        }
    }
    crate::key_colors::place::maps(&mut edits, colors, &key_chests)?;
    crate::slice::copies::share_but(&mut rf, &d, &seed.placements, &mut edits, &twins.locs())?;
    let pk: Pack = Pack::begin_for(load, TITLE_ID, mod_name, host)?;
    let mut rst: Option<Rst> = None;
    let mut grown: usize = 0;
    crate::staging::once("map", edits.iter().map(|e| e.file.as_str()))?;
    for e in &edits {
        let z: Vec<u8> = zs::compress_raw(&e.bytes, Some(3))?;
        pk.write_romfs(&e.file, &z)?;
        if e.bytes.len() > e.old_len {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                t.grow(&e.file, e.old_len as u64, e.bytes.len() as u64, MARGIN)?;
                grown += 1;
            }
        }
    }
    let mut upgrades: BS<(String, Size)> = BS::new();
    for e in &edits {
        upgrades.extend(e.used.iter().cloned());
    }
    let mut extra: usize = 0;
    let mut scrub_rows: usize = 0;
    let wraps: Vec<(u64, String)> = edits.iter().flat_map(|e| e.wraps.clone()).collect();
    let touched: Vec<u64> = edits.iter().flat_map(|e| e.touched.clone()).collect();
    let retarget: Vec<(u64, Size)> = crate::chest_size::retargets(&sizes, &moves);
    let (mut special_outs, kids): (Vec<crate::staging::Out>, Vec<(String, String)>) = if wraps.is_empty() && retarget.is_empty() && !touched.contains(&special::DAMPE_HOOK) {
        (Vec::new(), Vec::new())
    } else {
        special::stage(&mut rf, &wraps, &retarget, &touched)?
    };
    let mut kid_rows: bool = !kids.is_empty() && upgrades.is_empty() && !roam;
    let placed: BM<String, &'static str> = flow_wraps(&d, seed);
    let chest_fams: BS<&str> = upgrades.iter().map(|u| u.0.as_str()).collect();
    let gs: Vec<crate::progressive::Grant> = wrap_grants(&d, seed, &chest_fams, &placed);
    let cow_grants: Vec<crate::flow_extra::cows::ProgressiveGrant> = crate::flow_extra::cows::progressive_grants(&d, &placed)?;
    if !upgrades.is_empty() || roam || !keys.is_empty() || gr.active() || !passes.silver_used.is_empty() || !passes.souls_used.is_empty() {
        let mut outs: Vec<crate::staging::Out> = if !upgrades.is_empty() || roam || !keys.is_empty() { stage_upgrades(&mut rf, &upgrades, None, &kids, &keys, !roam, p.bag)? } else { Vec::new() };
        crate::dungeon_grant::stage(&mut rf, &mut outs, &gr, &passes.marks.used)?;
        crate::slice::silver::stage(&mut rf, &mut outs, &passes.silver_used)?;
        crate::boss_souls::chest::stage(&mut rf, &mut outs, &passes.souls_used)?;
        scrub_rows = crate::scrubs_b::stage_rows(&mut rf, &scrub_jobs, &mut outs, false)?;
        if kid_rows && merge_kids(&mut rf, &mut outs, &kids)? {
            kid_rows = false;
        }
        crate::staging::once("chest event", outs.iter().map(|o| o.path.as_str()))?;
        for o in outs {
            pk.write_romfs(&o.path, &o.z)?;
            extra += 1;
            if o.new > o.old {
                if rst.is_none() {
                    rst = Some(rsizetable::load(&mut rf)?);
                }
                if let Some(t) = rst.as_mut()
                    && t.grow(&o.path, o.old as u64, o.new as u64, MARGIN)?.is_some()
                {
                    grown += 1;
                }
            }
        }
    }
    if kid_rows {
        special_outs.push(crate::staging::rewrite(&mut rf, crate::progressive::ANALYZED_TABLE, |raw| child_rows(raw, &kids))?);
    }
    let mut staged: Stage = flow_locations::stage_merged(&mut rf, &d.flow, &flows, &gs, &cow_grants, &placed, &FlowOpts { songs: p.songs != Songs::Off, untested: true, cuts: p.qol.cuts(), bag: p.bag })?;
    crate::scrubs_b::stage_flow(&mut rf, &scrub_jobs, &mut staged.files)?;
    crate::scrub_prices::stage(&mut rf, &d, seed, p.rewards.scrub_prices, &mut staged.files)?;
    crate::scrubs_b::shared_ammo(&mut rf, &mut staged.files, p.bag)?;
    crate::merchant_prices::stage_medigoron(&mut rf, seed, p.rewards.merchant_prices, p.rewards.medigoron, &mut staged.files)?;
    if p.songs != Songs::Off {
        crate::song_lessons::stage_flow(&mut rf, &mut staged.files)?;
    }
    // Dungeon items in reward events: window-only copies of their give routines and the credit
    // (crate::gift_keys). The Light Arrows item get wants the copy of its routine too.
    let key_at = |loc: &str| -> Option<(crate::gift_keys::Item, &'static str)> {
        gift_keys.iter().find(|g| g.location == loc).map(|g| (g.item, g.dungeon)).or_else(|| flow_cs.iter().find(|c| c.loc == loc && crate::flow_extra::scripted(loc)).map(|c| (c.item, c.dungeon)))
    };
    let held_keys: Vec<crate::gift_keys::Item> = crate::story_skip::item_get_checks(p.story, p.endings, !p.gates.zelda).iter().filter_map(|l| key_at(l)).map(|k| k.0).collect();
    let windows: Vec<(&str, &str)> = if held_keys.is_empty() { Vec::new() } else { vec![crate::story_skip::ITEM_GET] };
    let small_held: bool = held_keys.contains(&crate::gift_keys::Item::Small);
    crate::gift_keys::apply(&mut rf, &mut staged.files, &gift_keys, &windows, small_held)?;
    if let Some(h) = p.triforce {
        crate::triforce::stage_gifts(&mut rf, &mut staged.files, &crate::triforce::gifts(&d, seed), h)?;
    }
    // A special chest in a flow the location edits also changed (the Iron Boots chest next to King
    // Zora's thaw gift in SageOfWater) takes its edit on top of them: its own copy was rebuilt
    // from the game's file and, written later, put King Zora's Zora Tunic back.
    let both: Vec<String> = special_outs.iter().filter(|o| staged.files.iter().any(|f| f.path == o.path)).map(|o| o.path.clone()).collect();
    for path in &both {
        if let Some(f) = staged.files.iter_mut().find(|f| f.path == *path) {
            let id: Option<u32> = crate::flow_locations::dict_id(&f.z);
            let raw: Vec<u8> = rf.zs.decompress(&f.z)?;
            let out: Vec<u8> = special::edit_raw(path, &raw, &wraps, &retarget, &touched)?;
            f.new = out.len();
            f.z = crate::zs::compress_raw(&out, id)?;
        }
        special_outs.retain(|o| o.path != *path);
    }
    crate::staging::once("reward event", staged.files.iter().map(|f| f.path.as_str()))?;
    for f in &staged.files {
        pk.write_romfs(&f.path, &f.z)?;
        if f.new > f.old {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut()
                && t.grow(&f.path, f.old as u64, f.new as u64, MARGIN)?.is_some()
            {
                grown += 1;
            }
        }
    }
    let mut more: Vec<crate::staging::Out> = special_outs;
    let hearts: Vec<(u64, Vec<String>)> = edits.iter().flat_map(|e| e.hearts.clone()).collect();
    let quiet: Vec<&str> = crate::bomb_pickup::wanted(pot_ts.iter().map(|t| t.actor.as_str()).chain(ts.iter().map(|t| t.new_actor.as_str())).chain(skull_drops.iter().map(|x| x.actor.as_str())).chain(foes.spots.iter().map(|s| s.actor.as_str())));
    let work: PB = pk.work.join("romfs");
    // Only the holders without a gold twin keep the item themselves and need a permanent row.
    let pots: Vec<u64> = twins.legacy_rows();
    let mut marked: BS<(crate::dungeon_grant::Kind, &'static str)> = passes.marks.used.clone();
    marked.extend(crate::gift_keys::marked(&gift_keys));
    marked.extend(sent.iter().filter_map(|(i, d)| match i {
        crate::gift_keys::Item::Other(k) => Some((*k, *d)),
        crate::gift_keys::Item::Small | crate::gift_keys::Item::Soul(_) => None,
    }));
    // Boss keys, maps and compasses sold in a shop deal name their dungeon after the sale.
    for (loc, item) in &seed.placements {
        if !crate::shops::is_loc(loc) {
            continue;
        }
        if let Some(i) = d.item(item)
            && let Some(crate::gift_keys::Item::Other(k)) = crate::gift_keys::Item::of(&i.kind)
            && let Some(dg) = i.dungeon.as_deref().and_then(crate::dungeon_grant::struct_of)
        {
            marked.insert((k, dg));
        }
    }
    marked.extend(flow_cs.iter().chain(chest_cs.iter()).filter_map(|c| match c.item {
        crate::gift_keys::Item::Other(k) => Some((k, c.dungeon)),
        crate::gift_keys::Item::Small | crate::gift_keys::Item::Soul(_) => None,
    }));
    marked.extend(key_cs.iter().filter_map(|c| match c.item {
        crate::gift_keys::Item::Other(k) => Some((k, c.dungeon)),
        crate::gift_keys::Item::Small | crate::gift_keys::Item::Soul(_) => None,
    }));
    let mut traps: Vec<u64> = ts.iter().filter(|t| t.old_actor == crate::slice::trap_chests::ACTOR).map(|t| t.hash).collect();
    traps.extend(crate::slice::silver::trap_hashes(&d, seed));
    let c: crate::slice::stages::Ctx = crate::slice::stages::Ctx {
        d: &d,
        seed,
        p: &p,
        roam,
        keys: &keys,
        hearts: &hearts,
        marked: &marked,
        silver: &passes.silver_used,
        quiet: &quiet,
        work: &work,
        pots: &pots,
        scrub_jobs: &scrub_jobs,
        scrub_rows,
        traps: &traps,
    };
    crate::slice::stages::run(&mut rf, &c, &mut more)?;
    // Ground spots whose actor kept no saved row get one when another pickup stands there.
    let mut fresh: Vec<u64> = ts.iter().filter(|t| !t.heart_chest && crate::slice::pickups::needs_row(&t.name) && t.new_actor != t.old_actor).map(|t| t.hash).collect();
    if p.qol.one_race && !fresh.contains(&crate::qol::dampe_race::HEART) {
        fresh.push(crate::qol::dampe_race::HEART);
    }
    crate::pot_slice::rows::stage_new(&mut rf, &mut more, &fresh)?;
    crate::pot_slice::rows::stage_twins(&mut rf, &mut more, &twins.picks(), &twins.flags())?;
    crate::enemy_insanity::rows::stage(&mut rf, &mut more, &foes)?;
    crate::staging::once("staged", more.iter().map(|o| o.path.as_str()))?;
    for o in more {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if let Some(peer) = crate::song_models::size_peer(&o.path) {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut()
                && let Some(n) = t.get(&peer)
            {
                t.set_size(&o.path, n)?;
                grown += 1;
            }
            continue;
        }
        if o.new > o.old {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                if t.grow(&o.path, o.old as u64, o.new as u64, MARGIN)?.is_some() {
                    grown += 1;
                }
                if o.path.ends_with(".pack.zs") && rf.has(&o.path)? {
                    grown += crate::staging::grow_packed(&mut rf, t, &o)?;
                }
            }
        }
        if o.path == crate::key_log::MENU_PACK && (crate::key_log::silver_on(seed) || p.souls.on() || p.triforce.is_some() || p.tcg_keys) {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut()
                && crate::key_log::grow_menu(&mut rf, t, &o, true)?
            {
                grown += 1;
            }
        }
    }
    let ocarina_held: bool = crate::ocarina_hold::needed(&d, seed);
    if p.fast {
        extra += crate::fast::apply(&mut rf, &pk)?;
    }
    let mut state: crate::start_state::Ops = start_state(&d, seed, &p)?;
    if !state.items.is_empty() {
        let l: crate::flags::FlagList = crate::flags_build::load(&mut rf)?;
        crate::start_state::add_is_get(&mut state, |n| l.by_hash(crate::flags::hash_name(n) as u64).is_some());
    }
    let clock: bool = p.gates.zelda || p.open.time;
    // A child save boots at his place; an adult save boots as a plain adult start does and the
    // opening's map change (start_state above) sends him to his.
    let start: Option<crate::spawn::pool::Leg> = match &spawn {
        Some(r) => r.boot(p.age == crate::start_age::Age::Adult)?,
        None => None,
    };
    if p.intro || !state.is_empty() || p.opening_step().is_some() || clock || start.is_some() {
        let o: crate::intro_skip::Opts = if p.intro { crate::intro_skip::Opts::FULL } else { crate::intro_skip::Opts::default() };
        let (mut outs, _): (Vec<crate::staging::Out>, crate::intro_skip::Report) = crate::intro_skip::stage_all(&mut rf, o, &state, start.is_some())?;
        if let Some(to) = start {
            outs.extend(crate::spawn::boot::stage(&mut rf, to)?);
        }
        if let Some(st) = p.opening_step() {
            crate::start_defaults::opening::stage(&mut rf, &mut outs, st)?;
        }
        if p.gates.zelda {
            outs.push(crate::start_state::stage_free_quest(&mut rf)?);
        }
        crate::key_log::stage_table(&mut rf, &mut outs, &crate::quest_events::plan(&p), p.souls, crate::key_log::silver_on(seed), p.triforce.is_some(), p.tcg_keys)?;
        crate::staging::once("new game", outs.iter().map(|o| o.path.as_str()))?;
        for o in outs {
            pk.write_romfs(&o.path, &o.z)?;
            extra += 1;
            if o.new > o.old {
                if rst.is_none() {
                    rst = Some(rsizetable::load(&mut rf)?);
                }
                if let Some(t) = rst.as_mut()
                    && t.grow(&o.path, o.old as u64, o.new as u64, MARGIN)?.is_some()
                {
                    grown += 1;
                }
            }
        }
    }
    let mut late: Vec<crate::staging::Out> = if p.qol.any() || p.qol.gear_cycle { crate::qol::worked(&mut rf, &pk, &p.qol)? } else { Vec::new() };
    late.extend(crate::open_world::worked(&mut rf, &pk, &p.open)?);
    // Bombchu drops go first so the difficulty drop and surprise edits apply on top.
    if p.chu_drops {
        crate::chu_drops::stage(&mut rf, &mut late, &work)?;
    }
    crate::dungeon_fixes::stage(&mut rf, &mut late, &work)?;
    // Bugs drop without the empty-bottle lock: a filled first bottle never unlocks them.
    crate::difficulty::lottery::stage_free_bugs(&mut rf, &mut late, &work)?;
    let (difficulty_notes, swapped_leevers): (Vec<String>, bool) = crate::difficulty::worked_mode(&mut rf, &pk, &p.difficulty, &seed.seed, &crate::enemy_rando::swap_plando::parse_all(&seed.enemies)?, p.enemy_souls_mode, &mut late)?;
    if p.enhanced_camera {
        crate::enhanced_camera::worked(&mut rf, &pk, &mut late)?;
    }
    crate::merchant_prices::stage_bean(&mut rf, seed, p.rewards.merchant_prices, p.rewards.bean_sale, &mut late)?;
    // Scenes that are dropped: Link runs the item get with what their check holds.
    let marks: BM<String, String> = crate::slice::data::away().marks;
    let give_for = |loc: &str| -> crate::story_skip::SceneGive {
        let vanilla: String = d.flow.by_name(loc).and_then(|l| l.item.clone()).unwrap_or_default();
        crate::story_skip::SceneGive {
            actor: seed.drops.get(loc).cloned().or_else(|| flows.iter().find(|c| c.location == loc).map(|c| c.item.clone())).unwrap_or(vanilla),
            // An unshuffled prize keeps the tier check its guard gave it (flow_wrap::PRIZES).
            family: placed.get(loc).copied().or_else(|| {
                if seed.placements.contains_key(loc) {
                    None
                } else {
                    crate::slice::flow_wrap::PRIZES.iter().find(|x| x.0 == loc).map(|x| x.1)
                }
            }),
            key: key_at(loc),
            line: if p.debug_names { crate::debug_names::scene_line(&d, loc) } else { None },
            mark: marks.get(loc).cloned(),
            bag: p.bag,
        }
    };
    if p.story {
        late.extend(crate::story_skip::worked(&mut rf, &pk)?);
        crate::story_skip::stage_arrows_give(&mut rf, &mut late, &give_for(crate::lacs_key::LOC))?;
        crate::story_skip::stage_saria_give(&mut rf, &mut late, &give_for(crate::slice::flow_rules::SARIA))?;
        crate::field_palette::stage(&mut rf, &mut late, &work)?;
        crate::story_skip::stage_requiem(&mut rf, &mut late, &work)?;
        crate::story_skip::stage_arrows_row(&mut rf, &mut late, &work)?;
        crate::story_skip::stage_rauru_give(&mut rf, &mut late, &give_for(crate::story_skip::RAURU_LOC))?;
        for (loc, flow) in crate::story_skip::FAIRIES {
            crate::story_skip::stage_fairy_give(&mut rf, &mut late, &work, flow, &give_for(loc))?;
        }
        // Song lessons: the six played from other flows are dropped for the item get, and the
        // grant Sheik's six cut scenes jump to becomes the item get.
        for t in &crate::story_skip::SONG_TRIGGERS {
            let writes: Vec<crate::story_skip::Write> = crate::story_skip::scene_writes(&mut rf, t.give)?;
            let mut gives: Vec<crate::story_skip::SceneGive> = t.also.iter().map(|l| give_for(l)).collect();
            gives.push(give_for(t.loc));
            crate::story_skip::stage_late(&mut rf, &mut late, &work, t.flow, |b| crate::story_skip::patch_song_trigger(b, t, &writes, &gives))?;
        }
    }
    if p.endings {
        late.extend(crate::story_skip::worked_endings(&mut rf, &pk)?);
        let gives: Vec<(&str, &[&str], crate::story_skip::SceneGive)> = crate::story_skip::REWARD_SCENES.iter().map(|(loc, scene, extra)| (*scene, *extra, give_for(loc))).collect();
        crate::story_skip::stage_reward_gives(&mut rf, &mut late, &gives)?;
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::story_skip::ARROWS_FLOW, crate::story_skip::patch_last_sage)?;
        // Mido and Saria's scene on the way back from the Deku Tree (the open forest edit of
        // Mido's flow, staged later, applies on top).
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::story_skip::MIDO_FLOW, crate::story_skip::cut_mido_scene)?;
    }
    crate::crater_sheik::stage_flow(&mut rf, &mut late, &work)?;
    crate::fairy_prices::stage(&mut rf, &mut late, &work, p.rewards.fairy_prices, seed)?;
    if p.bridge {
        late.extend(crate::deku_bridge::worked(&mut rf, &pk)?);
    }
    if p.shops.on() {
        late.push(crate::shops::door::worked(&mut rf, &pk)?);
    }
    crate::story_skip::stage_late(&mut rf, &mut late, &work, "AllSage", crate::rainbow_bridge::patch_lacs_step)?;
    crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::medal_gate::WARP_FLOW, crate::medal_gate::patch_warp)?;
    if p.qol.any_fish {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::fishing::FLOW, crate::qol::fishing::patch)?;
    }
    crate::story_skip::stage_late(&mut rf, &mut late, &work, "DisplayShop", |b| {
        let f = b.flows.first_mut().ok_or(crate::error::Error::Format("child tunics: DisplayShop holds no flow"))?;
        crate::shelf::hook::child_tunics(f)?;
        crate::shelf::hook::bomb_bag(f, p.bag).map(|_| ())
    })?;
    crate::shelf::text::stage_no_bag(&mut rf, &mut late, &work)?;
    if ts.iter().any(|t| t.name == crate::slice::pickups::JAR_SPOT && t.new_actor != t.old_actor) {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::slice::pickups::JAR_FLOW, crate::slice::pickups::jar_patch)?;
    }
    if seed.placements.contains_key(crate::flow_extra::sun::LOC) {
        crate::story_skip::stage_sun_give(&mut rf, &mut late, &work, &give_for(crate::flow_extra::sun::LOC))?;
    }
    if seed.placements.contains_key(crate::flow_extra::goron_pot::LOC) {
        crate::story_skip::stage_goron_pot_give(&mut rf, &mut late, &work, &give_for(crate::flow_extra::goron_pot::LOC))?;
    }
    if p.master_sword {
        crate::master_sword::stage(&mut rf, &mut late, &work, &give_for(crate::master_sword::LOC))?;
    }
    if p.sot_swap {
        crate::sot_swap::stage(&mut rf, &mut late, &work, &p.door)?;
    }
    if let Some(b) = &bosses {
        crate::boss_shuffle::stage(&mut rf, &mut late, &work, b, p.qol.navi != crate::qol::navi_return::Mode::Off)?;
    }
    if p.qol.navi != crate::qol::navi_return::Mode::Off {
        let moved: Vec<usize> = bosses.as_ref().map(crate::boss_shuffle::arena::moved).unwrap_or_default();
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::boss_shuffle::FLOW, |f| crate::boss_shuffle::patch_door_undo(f, &moved))?;
    }
    if let Some(g) = grottos.as_ref().filter(|g| g.moved()) {
        crate::grotto_shuffle::stage(&mut rf, &mut late, &work, g)?;
    }
    crate::ganon_door::stage(&mut rf, &mut late, &work, &crate::ganon_door::needs(p.master_sword, p.qol.skip_escape, p.souls.ganon()))?;
    if p.npc.has(crate::npc_hints::Kind::Skulltulas) {
        crate::skull_dad::stage(&mut rf, &mut late, &work, p.skull_repeat.map_or(100, |r| i32::from(r.tokens)))?;
    }
    if let Some(r) = p.skull_repeat.as_ref().filter(|r| r.moved()) {
        crate::skull_repeat::stage(&mut rf, &mut late, &work, r)?;
    }
    if p.qol.free_scarecrow {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::scarecrow::FLOW, crate::qol::scarecrow::patch_flow)?;
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::scarecrow::COVER_FLOW, crate::qol::scarecrow::patch_cover)?;
    }
    if p.qol.first_dig {
        for flow in crate::qol::dampe_dig::FLOWS {
            crate::story_skip::stage_late(&mut rf, &mut late, &work, flow, crate::qol::dampe_dig::patch)?;
        }
    }
    if p.qol.one_race {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::dampe_race::FLOW, crate::qol::dampe_race::patch)?;
    }
    if p.qol.fast_session {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::skull_kid_session::FLOW, crate::qol::skull_kid_session::patch)?;
    }
    if p.qol.skip_escape {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::qol::tower_escape::FLOW, crate::qol::tower_escape::patch_flow)?;
    }
    // A Bow or Slingshot from any gift or pickup brings its starting bag, as a chest's does.
    crate::starter_bags::stage(&mut rf, &mut late, &work)?;
    crate::dungeon_packs::stage(&mut rf, &mut late, &work, &crate::dungeon_packs::credits(&d, seed))?;
    // Triforce pieces on the ground, in breakables and at Gold Skulltulas count in the pickup get.
    if let Some(h) = p.triforce.filter(|_| crate::triforce::picked_up(&d, seed)) {
        crate::triforce::stage_gets(&mut rf, &mut late, &work, h)?;
    }
    // The Master Sword as an item: held up standing like the other swords, and with a pickup pack.
    crate::master_sword::item::stage(&mut rf, &mut late, &work)?;
    crate::bombchu_bag::stage(&mut rf, &mut late, &work, p.bag)?;
    crate::pickup_tiers::stage(&mut rf, &mut late, &work, &crate::pickup_tiers::families(&d, seed))?;
    crate::bombchu_bag::guard::stage(&mut rf, &mut late, &work, p.bag)?;
    crate::ocarina_hold::stage(&mut rf, &mut late, &work, crate::ocarina_hold::picked_up(&d, seed))?;
    crate::ocarina_hold::stage_sales(&mut rf, &mut late, &work, &crate::ocarina_hold::sale_events(&d, &flows, &scrub_jobs))?;
    if crate::ocarina_hold::offered(&d, seed) || crate::slice::tcg_keys::medigoron(seed) {
        crate::ocarina_hold::stage_room(&mut rf, &mut late, &work)?;
    }
    if let Some(t) = ts.iter().find(|t| t.hash == crate::slice::treasure::FIRST && t.key.is_none() && crate::progressive::guarded(&t.new_actor, p.bag)) {
        crate::slice::treasure::stage_guard(&mut rf, &mut late, &work, &t.new_actor, p.bag)?;
    }
    // The dungeons start past their story scenes (the new game half is in stages::start_defaults).
    crate::dungeon_scenes::stage(&mut rf, &mut late, &work)?;
    if p.short {
        let extra: &[u32] = if p.tcg_keys { &[crate::slice::tcg_keys::WINDOW_CASE] } else { &[] };
        crate::short_get::stage(&mut rf, &mut late, &work, extra)?;
    }
    crate::entr::story::stage(&mut rf, seed, &mut late, &work)?;
    crate::key_log::stage_flows(&mut rf, &mut late, &work, &crate::quest_events::plan(&p), p.souls, crate::key_log::silver_on(seed), p.triforce.is_some(), p.tcg_keys)?;
    crate::open_world::stage_last(&mut rf, &mut late, &work)?;
    // The forest exit's first-visit write is cleared on top of the castle flow as the build left it
    // (it holds Malon's gift, Saria's gift and the owl cuts): rewriting it from the game's file here
    // dropped the location edits, and Malon handed out the Weird Egg whatever her check held.
    if clock {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::start_state::FIELD_FLOW, crate::start_state::keep_field_clock)?;
    }
    if p.gates.egg {
        crate::open_world::zelda::stage_egg(&mut rf, &mut late, &work)?;
    }
    // Saria waits in the meadow from the Zelda meeting on (always).
    crate::open_world::zelda::stage_meadow(&mut rf, &mut late, &work)?;
    // The Zelda meeting gives its two checks and goes straight to Hyrule Field (always, unless the
    // meeting is skipped altogether).
    if !p.gates.zelda {
        use crate::open_world::zelda::{LETTER_LOC, SONG_LOC};
        crate::open_world::zelda::stage_meeting(&mut rf, &mut late, &work, &give_for(LETTER_LOC), &give_for(SONG_LOC))?;
    }
    // Open Forest: the Kokiri keep their post-Deku state whatever later quests do (Mido keeps his
    // pre-Deku talk until Gohma).
    if p.gates.forest == crate::slice::support::Forest::Open {
        crate::open_world::kokiri::stage_late(&mut rf, &mut late, &work)?;
    }
    // Always: the Kokiri weeding and rock lifting rewards stay open for the whole childhood, on top
    // of their location edits and the Open Forest pins.
    crate::open_world::kokiri_gifts::stage_late(&mut rf, &mut late, &work)?;
    crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::door_open::SWAP_ENTRY, crate::door_open::patch_swap)?;
    // Always on: each age's own trade items in the slot, and switching between the held ones. The
    // hand ins and the quest only follow the trade items when those are shuffled.
    crate::open_world::trade_shuffle::stage(&mut rf, &mut late, &work, p.rewards.trade)?;
    if p.rewards.prize_text {
        crate::prize_text::ammo::stage(&mut rf, &mut late, &work, &d, seed, p.qol.any_fish, &p.npc, p.rewards.prize_reveal)?;
        crate::prize_text::dig::stage(&mut rf, &mut late, &work, &d, seed, &order.assign)?;
    }
    if p.difficulty.hurt == crate::difficulty::hurt::Hurt::God {
        for pack in crate::no_knockback::PACKS {
            crate::story_skip::stage_late_file(&mut rf, &mut late, &work, pack, crate::no_knockback::patch_pack)?;
        }
    }
    crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::story_skip::ENDING_FLOW, crate::sage_order::patch)?;
    crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::sage_order::PRELUDE_FLOW, crate::sage_order::patch_prelude)?;
    if p.fast {
        crate::story_skip::stage_late(&mut rf, &mut late, &work, crate::fast::reveal::GIVE_FLOW, crate::fast::reveal::patch_give)?;
    }
    let giant: bool = p.difficulty.gate_list().iter().any(|g| g.new_kind == crate::difficulty::gates::LEEVER_GIANT);
    let custom_placed: crate::custom_enemies::Placed = crate::custom_enemies::scan_placed(&mut rf, &late, giant, swapped_leevers)?;
    let sized_placed: Vec<(String, crate::difficulty::size_data::Tier)> = match p.difficulty.sizes()? {
        Some(t) => crate::difficulty::size_place::placed(&mut rf, &late, t)?,
        None => Vec::new(),
    };
    let mut debug_missed: Vec<String> = Vec::new();
    crate::staging::once("late", late.iter().map(|o| o.path.as_str()))?;
    for o in late {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if o.new > o.old || o.path.ends_with(".pack.zs") {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                grown += crate::staging::grow_out(&mut rf, t, &o)?;
            }
        }
    }
    if p.difficulty.backup {
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            crate::difficulty::backup::size(&mut rf, t)?;
        }
    }
    if p.difficulty.encounters {
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            crate::difficulty::surprises::size(&mut rf, t)?;
        }
    }
    if p.difficulty.bowling {
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            crate::difficulty::bowling::size(&mut rf, t)?;
        }
    }
    if p.difficulty.no_bottles {
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            crate::difficulty::battle_bgm::size(&mut rf, t)?;
        }
    }
    if p.enhanced_camera {
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            grown += crate::enhanced_camera::play_size(&mut rf, t)?;
        }
    }
    // The merged carpenter and Link the Goron schedules need their parsed size, not their file growth.
    if rst.is_none() {
        rst = Some(rsizetable::load(&mut rf)?);
    }
    if let Some(t) = rst.as_mut() {
        grown += crate::open_world::fortress::budget(&mut rf, t)?;
        grown += crate::open_world::rolling_goron::budget(&mut rf, t)?;
    }
    extra += crate::slice::skull_kit::write(&mut rf, &pk, &mut rst, &skull_drops, kit_pool)?;
    let (cow_files, cow_lines): (usize, Vec<String>) = crate::cow_clone::write(&mut rf, &pk, &mut rst)?;
    extra += cow_files;
    extra += crate::triforce_look::write(&mut rf, &pk, &mut rst, p.triforce.is_some())?;
    extra += crate::custom_enemies::write_placed(&mut rf, &pk, &mut rst, &custom_placed, p.difficulty.encounters)?;
    let volvagia_lines: Vec<String> = if p.difficulty.volvagia {
        let (n, l): (usize, Vec<String>) = crate::custom_enemies::volvagia::write(&mut rf, &pk, &mut rst)?;
        extra += n;
        l
    } else {
        Vec::new()
    };
    let mega_lines: Vec<String> = if p.difficulty.mega_like {
        let (n, l): (usize, Vec<String>) = crate::custom_enemies::likelike_storage::write(&mut rf, &pk, &mut rst)?;
        extra += n;
        l
    } else {
        Vec::new()
    };
    if let Some(t) = p.difficulty.sizes()? {
        extra += crate::difficulty::size_place::write(&mut rf, &pk, &mut rst, &sized_placed, t, p.difficulty.pin_life())?;
    }
    if p.open.epona {
        extra += crate::open_world::write_epona_event(&mut rf, &pk, &mut rst)?;
    }
    if p.debug_names || !key_cs.is_empty() || !flow_cs.is_empty() || !chest_cs.is_empty() {
        let mut tail: Vec<crate::staging::Out> = Vec::new();
        let sales: Vec<(String, String)> = scrub_jobs.iter().map(|j| (j.sale.entry.clone(), j.scrub.location.clone())).collect();
        let mut scenes: BS<&str> = BS::new();
        if p.story {
            scenes.extend([crate::lacs_key::LOC, crate::slice::flow_rules::SARIA, crate::story_skip::RAURU_LOC]);
            scenes.extend(crate::story_skip::FAIRIES.iter().map(|f| f.0));
            for t in &crate::story_skip::SONG_TRIGGERS {
                scenes.insert(t.loc);
                scenes.extend(t.also.iter().copied());
            }
        }
        if p.endings {
            scenes.extend(crate::story_skip::REWARD_SCENES.iter().map(|r| r.0));
        }
        if p.debug_names {
            debug_missed = crate::debug_names::stage_flows(&mut rf, &d, &work, &mut tail, &scenes, &sales)?;
            crate::debug_names::stage_sweep(&mut rf, &d, &work, &mut tail)?;
        }
        // Dungeon items on the ground and at Gold Skulltulas credit their dungeon after the get.
        crate::dungeon_credit::gets::stage_key_credit(&mut rf, &work, &mut tail, &key_cs)?;
        let listed: Vec<crate::dungeon_credit::gets::LocCredit> = flow_cs.iter().filter(|c| !crate::flow_extra::scripted(&c.loc)).cloned().collect();
        crate::dungeon_credit::gets::stage_credit_flows(&mut rf, &d, &work, &mut tail, &listed, &sales)?;
        crate::dungeon_credit::gets::stage_credit_chests(&mut rf, &d, &work, &mut tail, &chest_cs)?;
        crate::staging::once("location name", tail.iter().map(|o| o.path.as_str()))?;
        for o in tail {
            pk.write_romfs(&o.path, &o.z)?;
            extra += 1;
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                grown += crate::staging::grow_out(&mut rf, t, &o)?;
            }
        }
    }
    let mut key_outs: Vec<crate::staging::Out> = Vec::new();
    crate::key_colors::actor::stage(&mut rf, &work, &mut key_outs, colors)?;
    if p.child_wallet {
        crate::child_wallet::look::stage(&mut rf, &work, &mut key_outs)?;
    }
    crate::pot_slice::twin::stage(&mut rf, &work, &mut key_outs, &twins)?;
    crate::enemy_insanity::give::stage(&mut rf, &work, &mut key_outs, &foes)?;
    if crate::slice::tcg_keys::ringed() {
        crate::key_colors::tcg_ring::files(&mut rf, &mut key_outs)?;
        crate::key_colors::tcg_ring::plain(&mut rf, &work, &mut key_outs)?;
        crate::key_colors::tcg_ring::wear_actor(&mut rf, &work, &mut key_outs)?;
    }
    crate::staging::once("key color", key_outs.iter().map(|o| o.path.as_str()))?;
    for o in key_outs {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            grown += crate::staging::grow_out(&mut rf, t, &o)?;
        }
    }
    if p.difficulty.no_hearts {
        let mut skip: BS<u64> = twins.legacy_rows().into_iter().collect();
        skip.extend(ts.iter().filter(|t| t.new_actor == crate::difficulty::drops::HEART_ACTOR).map(|t| t.hash));
        crate::difficulty::drops::cut_banc_hearts(&mut rf, &work, &mut rst, &skip)?;
    }
    let mut unmarked: Vec<String> = Vec::new();
    if !marks.is_empty() {
        let mut tail: Vec<crate::staging::Out> = Vec::new();
        crate::ap::checks::stage(&mut rf, &d, &work, &mut tail, &marks)?;
        crate::staging::once("Archipelago", tail.iter().map(|o| o.path.as_str()))?;
        for o in tail {
            pk.write_romfs(&o.path, &o.z)?;
            extra += 1;
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                grown += crate::staging::grow_out(&mut rf, t, &o)?;
            }
        }
        unmarked = crate::ap::checks::verify(&mut rf, &d, &work, &marks, &seed.placements)?;
    }
    if let Some(h) = hook.as_mut() {
        let mut outs: Vec<crate::staging::Out> = Vec::new();
        h(&mut rf, &work, &mut outs)?;
        crate::staging::once("hook", outs.iter().map(|o| o.path.as_str()))?;
        for o in outs {
            pk.write_romfs(&o.path, &o.z)?;
            extra += 1;
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                grown += crate::staging::grow_out(&mut rf, t, &o)?;
            }
        }
    }
    let bag_outs: Vec<crate::staging::Out> = crate::no_bag_view::stage(&mut rf, &pk.work.join("romfs"))?;
    crate::staging::once("bag view", bag_outs.iter().map(|o| o.path.as_str()))?;
    for o in bag_outs {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            grown += crate::staging::grow_out(&mut rf, t, &o)?;
        }
    }
    if p.fast {
        let o: crate::staging::Out = crate::fast::reveal::stage_chest(&mut rf, &pk.work.join("romfs"))?;
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            grown += crate::staging::grow_out(&mut rf, t, &o)?;
        }
    }
    // Last chest edit: the cow grotto rocks chest asks for the fairy note whatever event the
    // features above gave it (crate::note_chest).
    let note_outs: Vec<crate::staging::Out> = crate::note_chest::stage(&mut rf, &pk.work.join("romfs"))?;
    crate::staging::once("note chest", note_outs.iter().map(|o| o.path.as_str()))?;
    for o in note_outs {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if rst.is_none() {
            rst = Some(rsizetable::load(&mut rf)?);
        }
        if let Some(t) = rst.as_mut() {
            grown += crate::staging::grow_out(&mut rf, t, &o)?;
        }
    }
    crate::flow_extra::entries::check(&mut rf, &pk.work.join("romfs"))?;
    let loads: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> = crate::flow_extra::analyzed::worked(&mut rf, &pk.work.join("romfs"))?;
    if let Some((o, _)) = &loads {
        pk.write_romfs(&o.path, &o.z)?;
        extra += 1;
        if o.new > o.old {
            if rst.is_none() {
                rst = Some(rsizetable::load(&mut rf)?);
            }
            if let Some(t) = rst.as_mut() {
                grown += crate::staging::grow_out(&mut rf, t, o)?;
            }
        }
    }
    if host.one_table() && rst.is_none() {
        rst = Some(rsizetable::load(&mut rf)?);
    }
    let mut fold: Option<rsizetable::Fold> = None;
    if let Some(t) = &mut rst {
        if host.one_table() {
            fold = Some(rsizetable::fold_mods(t, load, mod_name)?);
        }
        pk.write_romfs(rsizetable::TABLE_PATH, &t.to_zs()?)?;
    }
    let chests: Vec<ChestLine> = lines(&ts, &edits);
    let side: usize = seed.placements.keys().filter(|k| crate::pot_slice::targets::is_loc(&d, k) || crate::slice::skulls::is_skull(&d, k) || crate::shops::seed::skip(k)).count();
    let counts: BuildCounts = BuildCounts {
        placed: seed.placements.len() - side,
        changed: chests.len(),
        unchanged: same,
        left_vanilla: d.scan.rows.len().saturating_sub(seed.placements.len() - side),
        files: edits.len() + staged.files.len() + extra,
        grown,
        flows: flows.len() + placed.len(),
    };
    let mut notes: Vec<String> = p.notes.clone();
    notes.extend(difficulty_notes);
    if !debug_missed.is_empty() {
        notes.push(format!("Debug location names could not hook: {}", debug_missed.join(", ")));
    }
    if !unmarked.is_empty() {
        notes.push(format!("The Archipelago client cannot see these checks, which hold your own items: {}", unmarked.join(", ")));
    }
    if ocarina_held {
        notes.push(crate::ocarina_hold::NOTE.to_string());
    }
    if p.rewards.prize_text {
        notes.push(crate::prize_text::note(p.rewards.prize_reveal).to_string());
        notes.extend(crate::prize_text::dig::note(&d, seed, &order.assign));
    }
    if p.chest_sizes {
        notes.push(crate::chest_size::report(resized_n + small_hearts.len()));
    }
    if p.world.on() && !seed.placements.keys().any(|k| pu::listed(&d, k)) {
        notes.retain(|n| !pu::is_note(n));
    }
    if !state.is_empty() {
        notes.push(format!(
            "A new game writes the skipped story: {} quest steps, {} quest states, {} flags, and these items: {}.",
            state.steps.len(),
            state.enums.len(),
            state.flags.len(),
            state.items.join(", ")
        ));
    }
    notes.extend(crate::slice::skull_edit::notes(&skull_drops));
    for b in &order.bad {
        notes.push(format!("Upgrade tier warning, generate this seed again with this build: {b}"));
    }
    notes.extend(crate::scrubs_b::notes(&scrub_jobs));
    notes.extend(gate_notes);
    if !upgrades.is_empty() {
        let n: usize = ts.iter().filter(|t| t.family.is_some()).map(|t| t.name.as_str()).collect::<BS<&str>>().len();
        notes.push(format!(
            "{n} chests hold upgrade items that the game resolves when the chest opens, so the first one found is always the first tier. This replaces the chest event flows, so remove any other mod that changes Dm_SY_Treasurebox or Dm_SY_TreasureboxSmall."
        ));
    }
    if !pot_ts.is_empty() {
        let n: usize = pot_ts.iter().filter(|t| !t.kind.wild()).map(|t| t.name.as_str()).collect::<BS<&str>>().len();
        let w: usize = pot_ts.iter().filter(|t| t.kind.wild()).map(|t| t.name.as_str()).collect::<BS<&str>>().len();
        if w == 0 {
            notes.push(format!("{n} pots, crates, flying pots or beehives hold other items, none of these edits is tested in the game yet:"));
        } else {
            notes.push(format!("{n} pots, crates, flying pots or beehives and {w} rocks or grass tufts hold other items, none of these edits is tested in the game yet:"));
        }
        notes.extend(crate::pot_slice::apply::lines(&pot_ts, LISTED));
        notes.extend(twins.note());
        notes.push(crate::slice::key_spots::LOST.to_string());
    }
    notes.extend(foes.note());
    if !flows.is_empty() {
        notes.push(format!("{} reward events changed in {} flow files:", flows.len(), staged.files.len()));
        for c in staged.changes.iter().take(LISTED) {
            notes.push(format!("  {} | {} | {} ({}) | {} -> {}", c.location, c.file, c.event, c.index, c.old, c.new));
        }
    }
    if !cow_lines.is_empty() {
        notes.push("Cows made into actor classes of their own, untested in the game:".to_string());
        notes.extend(cow_lines.iter().map(|l| format!("  {l}")));
    }
    if !volvagia_lines.is_empty() {
        notes.push("Volvagia roams, files made:".to_string());
        notes.extend(volvagia_lines.iter().map(|l| format!("  {l}")));
    }
    if !mega_lines.is_empty() {
        notes.push("Mega Like Likes, files made:".to_string());
        notes.extend(mega_lines.iter().map(|l| format!("  {l}")));
    }
    if let Some((_, a)) = &loads {
        notes.push(format!("{} events now load the flows their edited events call:", a.len()));
        notes.extend(crate::flow_extra::analyzed::lines(a));
    }
    if host == Host::Hookshot {
        notes.push("Written for Hookshot, under mods/<name>/romfs. Name the mod randomizer-<seed> so co-op reads coop-seed.txt. This mod keeps the larger size-table entry from every other mod that is on.".to_string());
    }
    if host == Host::Longshot {
        notes.push("Written for Longshot, under mods/<name>/romfs beside longshot.exe. This mod keeps the larger size-table entry from every other mod that is on, and Longshot adds the button prompts' entries when the game starts. Keep this seed the lowest mod in Longshot's list, so its copies of shared files win.".to_string());
    }
    if let Some(f) = &fold {
        if !f.unread.is_empty() {
            notes.push(format!(
                "Could not read the size table in: {}. Those entries were not copied, so turn this mod off or fix that table before you play.",
                f.unread.join(", ")
            ));
        }
    }
    if host == Host::Nx2navi {
        notes.push("Written for NX2navi, under mods/<name>/romfs. Turn it on in the launcher. The higher row in the load order wins a file both mods change.".to_string());
    }
    if !placed.is_empty() {
        notes.push(format!("{} flow locations hand out upgrade items that the game resolves by ownership.", placed.len()));
    }
    pk.swap()?;
    if host == Host::Hookshot {
        std::fs::write(pk.root.join("coop-seed.txt"), format!("{}\n", coop_word(&seed.seed)))?;
    }
    let report: String = describe(&counts, &pk.root, &chests, &notes);
    Ok(Built { root: pk.root, counts, chests, report })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_heart::{CHEST, HEART};
    use crate::progressive::{guarded, needs_every_holder};
    use crate::slice::banc::find;
    use crate::slice::data::State;
    use crate::byml::Node;

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn a_longshot_build_folds_the_other_mods_tables_and_writes_no_coop_file() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let g = crate::slice::generate::generate_data(&d, &crate::settings::Settings::default(), "longshot build", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/longshot_mods");
        let _ = std::fs::remove_dir_all(&load);
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut other: Rst = rsizetable::load(&mut rf).unwrap();
        other.set_size("OotrrTest/only_in_other.bin", 4321).unwrap();
        for m in ["00-other", "zz-late"] {
            let p: PB = load.join(m).join("romfs").join(rsizetable::TABLE_PATH);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, other.to_zs().unwrap()).unwrap();
        }
        let b: Built = build_for(&g.seed_file, &root, &load, "ootrr-longshot", Host::Longshot).unwrap();
        assert_eq!(b.root, load.join("ootrr-longshot"));
        assert!(!b.root.join("coop-seed.txt").exists());
        let ours: Rst = Rst::parse(&rf.zs.decompress(&std::fs::read(b.root.join("romfs").join(rsizetable::TABLE_PATH)).unwrap()).unwrap()).unwrap();
        assert_eq!(ours.get("OotrrTest/only_in_other.bin"), Some(4321));
        assert!(b.report.contains("Written for Longshot"), "{}", b.report);
        let _ = std::fs::remove_dir_all(&load);
    }

    fn trials_seed(random: bool) -> SeedFile {
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::ganon_trials::RANDOM, crate::settings::Value::Bool(random)).unwrap();
        let f: SeedFile = SeedFile::new("hand made random", &s, &d.scan.game, BM::new()).unwrap();
        assert_eq!(crate::ganon_trials::unsettled(&f.settings().unwrap().settings), random);
        f
    }

    fn build_err(seed: &SeedFile) -> String {
        let none: PB = std::env::temp_dir().join("ootrr-no-such-romfs");
        let load: PB = std::env::temp_dir().join("ootrr-t4-none");
        let r: Res<Built> = build_data(Data::load().unwrap(), seed, &none, &load, "ootrr-t4", Host::Eden, &Extra::default(), None);
        r.err().unwrap().to_string()
    }

    #[test]
    fn a_seed_file_that_still_says_random_trials_is_refused_before_the_game_is_read() {
        let e: String = build_err(&trials_seed(true));
        assert_eq!(e, crate::ganon_trials::UNSETTLED);
    }

    #[test]
    fn a_seed_file_without_random_trials_is_not_refused_as_unsettled() {
        let e: String = build_err(&trials_seed(false));
        assert_ne!(e, crate::ganon_trials::UNSETTLED);
    }

    #[test]
    fn a_generated_random_trials_seed_builds() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::ganon_trials::RANDOM, crate::settings::Value::Bool(true)).unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "random trials build", &crate::slice::generate::GenOpts::default()).unwrap();
        assert!(!crate::ganon_trials::unsettled(&g.seed_file.settings().unwrap().settings));
        let load: PB = std::env::temp_dir().join("ootrr-t4");
        let _ = std::fs::remove_dir_all(&load);
        let r: Res<Built> = build_for(&g.seed_file, &root, &load, "ootrr-t4", Host::Eden);
        let _ = std::fs::remove_dir_all(&load);
        let b: Built = r.unwrap();
        assert!(b.counts.placed > 0, "{:?}", b.counts);
    }

    #[test]
    fn a_full_build_with_the_difficulty_settings_keeps_three_mega_like_likes_in_each_forest_map() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let j: crate::json::Json = crate::json::parse(r#"{"mega_like_likes": true, "enemy_regen": true, "fairy_helps_enemies": true, "enemy_backup": true, "enemies_respawn_sooner": true, "more_enemies": 200, "enemy_gates": true, "enemy_spawn_combo": true, "enemy_randomizer": true, "boss_minibosses": true, "boss_minions": true, "volvagia_roams": true, "random_fuses": true, "fireball_storms": true}"#).unwrap();
        let loaded: crate::settings::Loaded = crate::settings::Settings::from_json(&j).unwrap();
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let s: crate::settings::Settings = loaded.settings;
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "mega maps", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/mega_maps");
        let _ = std::fs::remove_dir_all(&load);
        let b: Built = build_for(&g.seed_file, &root, &load, "ootrr-mega", Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for m in crate::custom_enemies::likelike_storage::maps() {
            let z: Vec<u8> = std::fs::read(b.root.join("romfs").join(crate::custom_enemies::likelike_storage::banc(m))).unwrap();
            let y: Byml = Byml::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
            let megas: Vec<&Node> = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().filter(|a| a.get("Gyaml").and_then(|v| v.as_str()) == Some(crate::custom_enemies::likelike_storage::CLASS)).collect();
            assert_eq!(megas.len(), 3, "{m}");
            assert!(megas.iter().all(|a| a.get("Scale").is_none()), "{m}");
        }
        let mut timers = |class: &str| -> Vec<f32> {
            let z: Vec<u8> = std::fs::read(b.root.join("romfs").join(crate::custom_enemies::likelike_storage::pack_of(class))).unwrap();
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
            let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&crate::sarc::get(&es, crate::custom_enemies::likelike_storage::UTILITY_GRAPH).unwrap().data).unwrap();
            a.find_els(crate::difficulty::backup::TIMER).iter().filter_map(|&i| a.prop_f32(i, "RandomAddCountFrames").filter(|r| *r == crate::difficulty::backup::RANDOM_FRAMES).and_then(|_| a.prop_f32(i, "CountFrames"))).collect()
        };
        assert_eq!(timers(crate::custom_enemies::likelike_storage::BASE), vec![crate::difficulty::backup::FRAMES]);
        assert_eq!(timers(crate::custom_enemies::likelike_storage::CLASS), vec![crate::custom_enemies::likelike_storage::NEVER]);
        let _ = std::fs::remove_dir_all(&load);
    }

    fn actor(hash: u64, drop: &str) -> Node {
        Node::Map(vec![
            (
                "Dynamic".to_string(),
                Node::Map(vec![("Drop__DropActor".to_string(), Node::Str(drop.to_string()))]),
            ),
            ("Gyaml".to_string(), Node::Str("Obj_TBox_A_02".to_string())),
            ("Hash".to_string(), Node::U64(hash)),
            ("Translate".to_string(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
        ])
    }

    fn raw(list: Vec<Node>) -> Vec<u8> {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(list))]), version: 7, big: false }
            .write()
            .unwrap()
    }

    fn target(hash: u64, old: &str, new: &str) -> Target {
        Target {
            name: "Chest".to_string(),
            hash,
            files: vec!["Banc/Area/a.bcett.byml.zs".to_string()],
            old_item: "Old".to_string(),
            new_item: "New".to_string(),
            old_actor: old.to_string(),
            new_actor: new.to_string(),
            ev: None,
            family: None,
            key: None,
            heart_chest: false,
        }
    }

    #[test]
    fn edits_only_the_named_actor_and_reports_it() {
        let b: Vec<u8> = raw(vec![actor(1, "Item_A"), actor(2, "Item_B")]);
        let e: Edited = edit_file("Banc/Area/a.bcett.byml.zs", &b, &[target(2, "Item_B", "Item_C")]).unwrap().unwrap();
        let back: Byml = Byml::parse(&e.bytes).unwrap();
        assert_eq!(find(&back, "f", 1)[0].drop.as_deref(), Some("Item_A"));
        assert_eq!(find(&back, "f", 2)[0].drop.as_deref(), Some("Item_C"));
        assert_eq!(e.hits.len(), 1);
        assert_eq!(e.hits[0].1.pos, vec![1.0, 2.0, 3.0]);
        let l: Vec<ChestLine> = lines(&[target(2, "Item_B", "Item_C")], &[e]);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].area, "Area");
    }

    #[test]
    fn a_boss_heart_holding_a_minor_item_becomes_a_small_chest() {
        let heart = |h: u64| -> Node {
            Node::Map(vec![
                ("Gyaml".to_string(), Node::Str(HEART.to_string())),
                ("Hash".to_string(), Node::U64(h)),
                ("Translate".to_string(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
            ])
        };
        let b: Vec<u8> = raw(vec![heart(1), heart(2)]);
        let chest = |h: u64, new: &str| Target { heart_chest: true, ..target(h, HEART, new) };
        let ts: Vec<Target> = vec![chest(1, "TBox_Rupee_Red"), chest(2, "Item_Hookshot")];
        let e: Edited = edit_file_with("Banc/Area/a.bcett.byml.zs", &b, &ts, false, &BS::from([1]), &BM::new(), &BS::new(), crate::bombchu_bag::Bag::One).unwrap().unwrap();
        let back: Byml = Byml::parse(&e.bytes).unwrap();
        let g: Vec<&str> = back.root.get("Actors").unwrap().as_arr().unwrap().iter().map(|a| a.get("Gyaml").unwrap().as_str().unwrap()).collect();
        assert_eq!(g, vec!["Obj_TBox_A_01", CHEST]);
        assert_eq!(e.hearts.len(), 2);
    }

    #[test]
    fn a_boss_heart_with_a_ground_pickup_becomes_that_pickup_and_needs_no_unlock() {
        let heart = |h: u64| -> Node {
            Node::Map(vec![
                ("Gyaml".to_string(), Node::Str(HEART.to_string())),
                ("Hash".to_string(), Node::U64(h)),
                ("Translate".to_string(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
            ])
        };
        let b: Vec<u8> = raw(vec![heart(1)]);
        let e: Edited = edit_file_with("Banc/Area/a.bcett.byml.zs", &b, &[target(1, HEART, "Obj_Hookshot")], false, &BS::new(), &BM::new(), &BS::new(), crate::bombchu_bag::Bag::One).unwrap().unwrap();
        let back: Byml = Byml::parse(&e.bytes).unwrap();
        let a: &Node = &back.root.get("Actors").unwrap().as_arr().unwrap()[0];
        assert_eq!(a.get("Gyaml").and_then(|v| v.as_str()), Some("Obj_Hookshot"));
        assert!(a.get("Dynamic").and_then(|d| d.get("Drop__DropActor")).is_none());
        assert!(e.hearts.is_empty());
    }

    #[test]
    fn a_file_without_the_hash_is_untouched() {
        let b: Vec<u8> = raw(vec![actor(1, "Item_A")]);
        assert!(edit_file("Banc/Area/a.bcett.byml.zs", &b, &[target(5, "Item_A", "X")]).unwrap().is_none());
    }

    #[test]
    fn a_changed_game_is_refused() {
        let b: Vec<u8> = raw(vec![actor(1, "Item_Other")]);
        assert!(edit_file("Banc/Area/a.bcett.byml.zs", &b, &[target(1, "Item_A", "X")]).is_err());
    }

    #[test]
    fn same_length_names_keep_the_file_size() {
        let b: Vec<u8> = raw(vec![actor(1, "Item_A")]);
        let e: Edited = edit_file("Banc/Area/a.bcett.byml.zs", &b, &[target(1, "Item_A", "Item_Z")]).unwrap().unwrap();
        assert_eq!(e.bytes.len(), b.len());
    }

    #[test]
    fn coordinates_print_with_one_decimal() {
        assert_eq!(coords(&[1.0, 2.26, -3.0]), "(1.0, 2.3, -3.0)");
        assert_eq!(coords(&[]), "(unknown)");
    }

    #[test]
    fn items_move_with_their_own_actors_so_progressive_tiers_stay_distinct() {
        use crate::settings::Settings;
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", crate::settings::Value::s("off")).unwrap();
        s.set("shuffle_smallkeys", crate::settings::Value::s("vanilla")).unwrap();
        s.set(crate::bombchu_bag::SETTING, crate::settings::Value::s("one")).unwrap();
        for n in 0..3 {
            let g = generate_data(&d, &s, &format!("tiers {n}"), &GenOpts::default()).unwrap();
            let given: BM<String, String> = actors_for(&d, &g.seed_file).unwrap();
            let mut before: Vec<String> = Vec::new();
            let mut after: Vec<String> = Vec::new();
            for (loc, actor) in &given {
                let v: &str = &d.cat.by_name(loc).unwrap().item;
                // crate::green_rupees turns all shuffled green rupees but one blue, so the two
                // rupee kinds count as one here.
                let rupee = |a: &str| -> String {
                    match a {
                        "TBox_Rupee_Green" | "TBox_Rupee_Blue" | "Obj_Rupee_Green" | "Obj_Rupee_Blue" => "rupee 1 or 5".to_string(),
                        _ => a.to_string(),
                    }
                };
                before.push(match v {
                    "Obj_GerudoValley_Heart_Piece" => "Obj_Heart_Piece".to_string(),
                    "Obj_Bottle_Letter" => "Item_Bottle_Letter".to_string(),
                    _ => rupee(v),
                });
                after.push(rupee(actor));
            }
            before.sort();
            after.sort();
            let bag: usize = after.iter().filter(|a| *a == crate::bombchu_bag::ACTOR).count();
            assert_eq!(bag, 1, "seed tiers {n}");
            after.retain(|a| a != crate::bombchu_bag::ACTOR);
            let mut rest: Vec<String> = before.clone();
            for a in &after {
                if let Some(i) = rest.iter().position(|b| b == a) {
                    rest.remove(i);
                }
            }
            assert_eq!(rest.len(), 1, "seed tiers {n}: the bag took one shuffled spot");
            let gave: usize = before.iter().position(|b| *b == rest[0]).unwrap();
            before.remove(gave);
            assert_eq!(before, after, "seed tiers {n}");
            let (ts, same, flows): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &g.seed_file).unwrap();
            let moved: std::collections::BTreeSet<&str> = ts.iter().map(|t| t.name.as_str()).filter(|n| g.seed_file.placements.contains_key(*n)).collect();
            assert_eq!(moved.len() + same + flows.len(), g.seed_file.placements.len());
        }
    }

    #[test]
    fn upgrade_chests_route_through_the_wrappers_unless_exact_tiers_matter() {
        use crate::settings::Settings;
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        assert!(d.holders("Strength").contains(&"GC Darunias Joy"));
        let mut seen: BS<&'static str> = BS::new();
        for n in 0..4 {
            let g = generate_data(&d, &Settings::default(), &format!("wrap {n}"), &GenOpts::default()).unwrap();
            let (ts, _, _): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &g.seed_file).unwrap();
            let views: BM<String, String> = crate::slice::tier_order::chest_views(&d, &g.seed_file).unwrap();
            // Freestanding spots and boss hearts hand out a fixed tier (slice::tier_order), not a chest wrapper.
            for t in ts.iter().filter(|t| !d.cat.by_name(&t.name).is_some_and(|c| crate::slice::pickups::is_world(c) || c.kind == "bossheart")) {
                match (t.family, d.family(&t.new_item)) {
                    (Some(f), _) => {
                        seen.insert(f);
                        assert_eq!(t.new_actor, crate::slice::chest_targets::chest_drop(f, views.get(&t.name).map(|s| s.as_str())).unwrap());
                        assert!(
                            !needs_every_holder(f) || d.holders(f).iter().all(|h| g.seed_file.placements.contains_key(*h) || d.wrappable(h)),
                            "{f}"
                        );
                    }
                    (None, Some(f)) => {
                        assert!(needs_every_holder(f), "{} {f}", t.name);
                        assert!(!d.holders(f).iter().all(|h| g.seed_file.placements.contains_key(*h) || d.wrappable(h)), "{} {f}", t.name);
                    }
                    (None, None) => {}
                }
            }
        }
        assert!(!seen.is_empty());
    }

    #[test]
    fn pot_placements_leave_the_chest_actor_pools_balanced() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("off")).unwrap();
        s.set("shuffle_pots", Value::s("all")).unwrap();
        for n in 0..3 {
            let g = generate_data(&d, &s, &format!("potpool {n}"), &GenOpts::default()).unwrap();
            let given: BM<String, String> = actors_for(&d, &g.seed_file).unwrap();
            let pots: usize = g.seed_file.placements.keys().filter(|k| d.pots.has(k)).count();
            assert!(pots > 20);
            assert!(g.seed_file.placements.keys().filter(|k| d.pots.has(k)).all(|k| !given.contains_key(k.as_str())));
            let (ts, same, flows): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &g.seed_file).unwrap();
            let moved: BS<&str> = ts.iter().map(|t| t.name.as_str()).filter(|n| g.seed_file.placements.contains_key(*n)).collect();
            assert_eq!(moved.len() + same + flows.len() + pots, g.seed_file.placements.len());
        }
    }

    #[test]
    fn reward_events_become_flow_choices_with_accepted_actors() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        let mut st: Settings = Settings::default();
        st.set("shuffle_rewards", Value::s("supported")).unwrap();
        let g = generate_data(&d, &st, "rewards", &GenOpts::default()).unwrap();
        let (_, _, flows): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &g.seed_file).unwrap();
        assert!(!flows.is_empty());
        for c in &flows {
            // Reward events hand out any item a chest gives, through its chest content actor (#24).
            let allowed: bool = g.seed_file.placements.get(&c.location).and_then(|it| d.item(it)).is_some_and(|i| crate::slice::flow_rules::allows(&d, &c.location, i) || crate::slice::flow_rules::linked(i, &c.item));
            assert!(d.flow.usable(&c.item) || crate::slice::flow_rules::ANY_POUCH.contains(&c.location.as_str()) || crate::ocarina_hold::is_form(&c.item) || allowed, "{} -> {}", c.location, c.item);
            assert!(d.flow_ok(&c.location), "{}", c.location);
        }
        let mut vanilla: Settings = Settings::default();
        vanilla.set("shuffle_rewards", Value::s("off")).unwrap();
        let off = generate_data(&d, &vanilla, "rewards", &GenOpts::default()).unwrap();
        let (_, _, none): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &off.seed_file).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn every_flow_placement_is_a_choice_or_a_wrap_and_rupee_forms_follow_the_destination() {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        let mut st: Settings = Settings::default();
        st.set("shuffle_chests", Value::s("all")).unwrap();
        st.set("shuffle_rewards", Value::s("supported")).unwrap();
        for n in 0..3 {
            let g = generate_data(&d, &st, &format!("split {n}"), &GenOpts::default()).unwrap();
            let (ts, same, flows): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &g.seed_file).unwrap();
            let wrapped: BM<String, &'static str> = flow_wraps(&d, &g.seed_file);
            let moved: BS<&str> = ts.iter().map(|t| t.name.as_str()).filter(|n| g.seed_file.placements.contains_key(*n)).collect();
            assert_eq!(moved.len() + same + flows.len() + wrapped.len(), g.seed_file.placements.len(), "seed split {n}");
            for (loc, f) in &wrapped {
                assert_eq!(d.family(&g.seed_file.placements[loc]), Some(*f));
                assert!(d.flow_ok(loc));
            }
            // Every flow location takes every item: the build stages the choices in untested mode,
            // so a name no game flow hands out is listed as untested instead of refused.
            let songs: bool = plan(&st).unwrap().songs != Songs::Off;
            let (_, _, untested): (Vec<crate::flow_locations::Change>, usize, Vec<String>) =
                crate::flow_locations::plan(&d.flow, &flows, &FlowOpts { songs, untested: true, ..FlowOpts::default() }).unwrap_or_else(|e| panic!("seed split {n}: {e}"));
            for c in &flows {
                // Reward events hand out any item a chest gives, through its chest content actor (#24).
                let allowed: bool = g.seed_file.placements.get(&c.location).and_then(|it| d.item(it)).is_some_and(|i| crate::slice::flow_rules::allows(&d, &c.location, i) || crate::slice::flow_rules::linked(i, &c.item));
                let known: bool = d.flow.usable(&c.item) || crate::slice::flow_rules::ANY_POUCH.contains(&c.location.as_str()) || crate::ocarina_hold::is_form(&c.item) || allowed;
                assert!(known || untested.contains(&c.item), "{} -> {}", c.location, c.item);
            }
            let given: BM<String, String> = actors_for(&d, &g.seed_file).unwrap();
            for (loc, actor) in &given {
                if !is_sale(&d, loc) {
                    assert!(!actor.starts_with("Obj_Rupee"), "{loc} {actor}");
                }
            }
        }
    }

    #[test]
    fn a_bomb_chest_always_takes_the_bomb_bag_guard() {
        use crate::settings::Settings;
        let d: Data = Data::load().unwrap();
        let homes: Vec<&crate::catalog::Loc> = d.cat.locs.iter().filter(|l| l.kind == "chest" && guarded(&l.item, crate::bombchu_bag::Bag::One) && d.state_of(&l.name) == Some(State::Eligible)).collect();
        assert!(!homes.is_empty());
        for l in &homes {
            let (home, item): (&str, &str) = (l.name.as_str(), d.vanilla_of(&l.name).unwrap());
            let m: BM<String, String> = [(home.to_string(), item.to_string())].into_iter().collect();
            let s: SeedFile = SeedFile::new("s", &Settings::default(), &d.scan.game, m).unwrap();
            let (ts, _, _): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &s).unwrap();
            assert!(ts.iter().any(|t| t.name == home && guarded(&t.new_actor, crate::bombchu_bag::Bag::One)), "{item}");
        }
        let s: SeedFile = SeedFile::new("s", &Settings::default(), &d.scan.game, BM::new()).unwrap();
        let (ts, _, _): (Vec<Target>, usize, Vec<Choice>) = targets(&d, &s).unwrap();
        for l in &homes {
            assert!(ts.iter().any(|t| t.name == l.name && t.new_actor == l.item), "{}", l.name);
        }
    }

    fn code(rel: &str) -> String {
        let p: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("src").join(rel);
        let t: String = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        t.split("#[cfg(test)]\nmod tests").next().unwrap().to_string()
    }

    fn args_of(text: &str, call: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (i, _) in text.match_indices(call) {
            let before: Option<char> = text[..i].chars().last();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') || text[..i].ends_with("fn ") {
                continue;
            }
            let rest: &str = &text[i + call.len()..];
            let mut depth: usize = 1;
            let end: usize = rest
                .char_indices()
                .find(|(_, c)| {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                })
                .map(|(j, _)| j)
                .unwrap();
            out.push(rest[..end].to_string());
        }
        out
    }

    #[test]
    fn every_check_given_through_the_item_get_is_an_item_get_check() {
        use crate::story_skip::{FAIRIES, REWARD_SCENES, SONG_TRIGGERS};
        let listed: Vec<&str> = crate::story_skip::item_get_checks(true, true, true);
        let fairies_and_rewards: Vec<&str> = FAIRIES.iter().map(|f| f.0).chain(REWARD_SCENES.iter().map(|r| r.0)).collect();
        let known: Vec<(&str, Vec<&str>)> = vec![
            ("crate::lacs_key::LOC", vec![crate::lacs_key::LOC]),
            ("crate::slice::flow_rules::SARIA", vec![crate::slice::flow_rules::SARIA]),
            ("crate::story_skip::RAURU_LOC", vec![crate::story_skip::RAURU_LOC]),
            ("loc", fairies_and_rewards),
            ("l", SONG_TRIGGERS.iter().flat_map(|t| t.also.iter().copied()).collect()),
            ("t.loc", SONG_TRIGGERS.iter().map(|t| t.loc).collect()),
            ("crate::flow_extra::sun::LOC", vec![crate::flow_extra::sun::LOC]),
            ("crate::flow_extra::goron_pot::LOC", vec![crate::flow_extra::goron_pot::LOC]),
            ("crate::master_sword::LOC", vec![crate::master_sword::LOC]),
            ("LETTER_LOC", vec![crate::open_world::zelda::LETTER_LOC]),
            ("SONG_LOC", vec![crate::open_world::zelda::SONG_LOC]),
        ];
        let mut seen: Vec<String> = args_of(&code("slice/edit.rs"), "give_for(");
        seen.sort();
        seen.dedup();
        let mut want: Vec<String> = known.iter().map(|k| k.0.to_string()).collect();
        want.sort();
        assert_eq!(seen, want, "a give_for call was added or changed: add its checks to story_skip::item_get_checks and to this test");
        for (arg, locs) in &known {
            for l in locs {
                assert!(listed.contains(l), "{l} (give_for({arg})) is given through the item get but not in item_get_checks");
            }
        }
        let skip: String = code("story_skip.rs");
        assert_eq!(args_of(&skip, "item_get(").len(), 9, "an item_get call was added or removed: check its checks are in item_get_checks");
        let grants: Vec<String> = args_of(&skip, "patch_song_grant(");
        assert_eq!(grants, vec!["b, REQUIEM, REQUIEM_GRANT".to_string()]);
        assert!(listed.contains(&crate::story_skip::REQUIEM_LOC));
        let mut outside: usize = 0;
        for e in walkdir(&PB::from(env!("CARGO_MANIFEST_DIR")).join("src")) {
            let rel: String = e.strip_prefix(PB::from(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().to_string_lossy().replace('\\', "/");
            if rel == "story_skip.rs" {
                continue;
            }
            let t: String = code(&rel);
            outside += args_of(&t, "story_skip::give_item(").len() + args_of(&t, "story_skip::patch_song_grant(").len();
        }
        assert_eq!(outside, 3, "a give_item call was added or removed outside story_skip: check its checks are in item_get_checks");
        assert_eq!(args_of(&code("open_world/zelda.rs"), "story_skip::give_item(").len(), 2);
    }

    fn walkdir(d: &P) -> Vec<PB> {
        let mut out: Vec<PB> = Vec::new();
        for e in std::fs::read_dir(d).unwrap() {
            let p: PB = e.unwrap().path();
            if p.is_dir() {
                out.extend(walkdir(&p));
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
        out
    }

    #[test]
    fn a_small_key_at_song_from_impa_gets_the_key_copy_it_calls() {
        song_check_key("Song from Impa", "Small Key (Forest Temple)", &crate::item_window::key_name(crate::story_skip::ITEM_GET.1), &["DoorOfTime", "Goto_HyruleCastle"], "impa");
    }

    #[test]
    fn a_boss_key_at_the_ocarina_of_time_gets_the_window_copy_it_calls() {
        song_check_key("HF Ocarina of Time Item", "Boss Key (Forest Temple)", &crate::item_window::name(crate::story_skip::ITEM_GET.1), &["DoorOfTime"], "ocarina");
    }

    fn song_check_key(loc: &str, item: &str, entry: &str, callers: &[&str], dir: &str) {
        use crate::settings::{Settings, Value};
        use crate::slice::generate::{generate_data, GenOpts};
        let Some(root) = real() else { return };
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        for (k, v) in [("shuffle_rewards", "supported"), ("shuffle_songs", "anywhere"), ("shuffle_smallkeys", "keysanity"), ("shuffle_bosskeys", "keysanity"), ("shuffle_mapcompass", "keysanity"), ("skip_cutscenes", "all")] {
            s.set(k, Value::s(v)).unwrap();
        }
        for k in ["shuffle_ocarinas", "skip_intro", "faster_chests"] {
            s.set(k, Value::Bool(true)).unwrap();
        }
        let s: Settings = s.finish().unwrap();
        let mut hearts: Vec<&str> = vec![crate::slice::flow_rules::SARIA, crate::story_skip::REQUIEM_LOC, crate::open_world::zelda::LETTER_LOC];
        hearts.extend(crate::story_skip::FAIRIES.iter().map(|f| f.0));
        hearts.extend(crate::story_skip::SONG_TRIGGERS.iter().map(|t| t.loc));
        let mut plan: Vec<String> = hearts.iter().filter(|h| **h != loc).map(|h| format!("{h}=Piece of Heart")).collect();
        plan.push(format!("{}=Light Arrows", crate::lacs_key::LOC));
        plan.push(format!("{loc}={item}"));
        let o: GenOpts = GenOpts { extras: true, plando: plan.iter().map(|l| crate::slice::plando::parse(l).unwrap()).collect(), ..GenOpts::default() };
        let mut g: crate::slice::generate::Generated = generate_data(&d, &s, "1", &o).unwrap();
        assert_eq!(g.seed_file.placements.get(loc).map(|x| x.as_str()), Some(item));
        let dungeon = |i: &str| -> bool { d.item(i).is_some_and(|x| crate::gift_keys::Item::of(&x.kind).is_some()) };
        let gives = |l: &str| -> bool { l != loc && (crate::gift_keys::spot(&d, l) || crate::flow_extra::scripted(l)) };
        let others: Vec<String> = g.seed_file.placements.iter().filter(|(l, i)| gives(l) && dungeon(i)).map(|(l, _)| l.clone()).collect();
        let mut spare: Vec<String> = g.seed_file.placements.iter().filter(|(l, i)| d.cat.locs.iter().any(|c| c.name == **l && c.kind == "chest") && i.starts_with("Rupee")).map(|(l, _)| l.clone()).collect();
        for l in &others {
            let c: String = spare.pop().unwrap();
            let (a, b): (String, String) = (g.seed_file.placements[l].clone(), g.seed_file.placements[&c].clone());
            g.seed_file.placements.insert(l.clone(), b);
            g.seed_file.placements.insert(c, a);
        }
        assert!(!g.seed_file.placements.iter().any(|(l, i)| gives(l) && dungeon(i)));
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/song_check_key_mods").join(dir);
        let _ = std::fs::remove_dir_all(&load);
        let built: Res<Built> = build(&g.seed_file, &root, &load, "mod");
        let b: Built = match built {
            Ok(b) => b,
            Err(e) => {
                let n: usize = e.to_string().lines().filter(|l| l.contains(", which ")).count();
                println!("{loc} = {item}: the build stopped, {n} calls into a missing entry");
                panic!("{e}");
            }
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let flows: std::collections::HashMap<String, crate::bfevfl::Flow> = crate::flow_extra::analyzed::flows_in(&mut rf, &b.root.join("romfs")).unwrap();
        let get: &crate::bfevfl::Flow = flows.get(crate::story_skip::ITEM_GET.0).unwrap();
        assert!(get.entries.iter().any(|e| e.name == entry), "{loc}: {} has no {entry}", crate::story_skip::ITEM_GET.0);
        let calls: Vec<&str> = flows
            .iter()
            .flat_map(|(name, f)| f.events.iter().filter(|e| matches!(&e.kind, crate::bfevfl::Kind::Sub { flow, entry: en, .. } if flow == crate::story_skip::ITEM_GET.0 && en == entry)).map(move |_| name.as_str()))
            .collect();
        let mut src: crate::flow_extra::sim::Over = crate::flow_extra::sim::Over { disk: crate::flow_sim::load::Disk::new(Romfs::open(&root).unwrap(), None, Vec::new()), flows: std::collections::HashMap::new() };
        let bad: Vec<String> = crate::flow_extra::entries::missing(&mut src, &flows).unwrap();
        println!("{loc} = {item}: {} calls into {entry}, {} calls into a missing entry", calls.len(), bad.len());
        for c in callers {
            assert!(calls.contains(c), "{loc}: no call from {c} into {entry}: {calls:?}");
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let _ = std::fs::remove_dir_all(&load);
    }

    fn aged(age: &str, skip: bool) -> crate::settings::Settings {
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::start_age::SETTING, crate::settings::Value::s(age)).unwrap();
        s.set(crate::door_gate::SETTING, crate::settings::Value::s(crate::door_gate::OPEN)).unwrap();
        s.set("open_forest", crate::settings::Value::s("open")).unwrap();
        s.set(crate::open_world::zelda::SKIP, crate::settings::Value::Bool(skip)).unwrap();
        s
    }

    fn seed_of(d: &Data, s: &crate::settings::Settings) -> SeedFile {
        crate::slice::generate::generate_data(d, s, "a", &crate::slice::generate::GenOpts::default()).unwrap_or_else(|e| panic!("{e}")).seed_file
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn a_default_start_writes_no_adult_state() {
        let d: Data = Data::load().unwrap();
        let s: crate::settings::Settings = crate::settings::Settings::default();
        let p: crate::slice::support::Plan = plan(&s).unwrap();
        let o: crate::start_state::Ops = start_state(&d, &seed_of(&d, &s), &p).unwrap();
        assert_eq!(o.warp, None);
        assert!(!o.items.iter().any(|i| i == "Weapon_Sword_Master"), "{:?}", o.items);
        assert!(!o.flags.iter().any(|(n, _)| n == "Sequence_IsChildhood"), "{:?}", o.flags);
    }

    #[test]
    fn an_adult_start_gives_the_master_sword_and_rauru_item_and_warps_to_the_temple() {
        let d: Data = Data::load().unwrap();
        let s: crate::settings::Settings = aged("adult", false);
        let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        let mut seed: SeedFile = seed_of(&d, &s);
        seed.placements.insert(crate::story_skip::RAURU_LOC.to_string(), "Progressive Hookshot".to_string());
        let o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
        assert!(o.items.iter().any(|i| i == "Weapon_Sword_Master"), "{:?}", o.items);
        assert!(o.items.iter().any(|i| i == "Item_Hookshot"), "{:?}", o.items);
        assert_eq!(o.warp, Some(pair("Market_Adult", "LightPrelude")));
        assert!(o.flags.contains(&("Sequence_IsChildhood".to_string(), false)), "{:?}", o.flags);
    }

    #[test]
    fn an_adult_start_with_the_zelda_meeting_skipped_steps_two_hookshots_through_both_tiers() {
        let d: Data = Data::load().unwrap();
        let s: crate::settings::Settings = aged("adult", true);
        let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        let mut seed: SeedFile = seed_of(&d, &s);
        seed.placements.insert(crate::open_world::zelda::LETTER_LOC.to_string(), "Progressive Hookshot".to_string());
        seed.placements.insert(crate::story_skip::RAURU_LOC.to_string(), "Progressive Hookshot".to_string());
        let o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
        let n = |a: &str| o.items.iter().filter(|i| i.as_str() == a).count();
        assert_eq!(n("Item_Hookshot"), 1, "{:?}", o.items);
        assert_eq!(n("Item_Longshot"), 1, "{:?}", o.items);
        assert_eq!(o.warp, Some(pair("Market_Adult", "LightPrelude")));
    }

    fn sworded(age: &str, skip: bool, shuffled: bool) -> crate::settings::Settings {
        let mut s: crate::settings::Settings = aged(age, skip);
        s.set(crate::master_sword::SETTING, crate::settings::Value::Bool(shuffled)).unwrap();
        s
    }

    fn equip_of(o: &crate::start_state::Ops) -> Vec<String> {
        o.strs.iter().filter(|(k, _)| k == "PlayerStatus.EquipWeapon").map(|(_, v)| v.clone()).collect()
    }

    fn swords_in(o: &crate::start_state::Ops) -> usize {
        o.items.iter().filter(|i| i.as_str() == crate::master_sword::SWORD).count()
    }

    fn sword_free(d: &Data, s: &crate::settings::Settings, skip: bool) -> SeedFile {
        let mut seed: SeedFile = seed_of(d, s);
        seed.placements.insert(crate::story_skip::RAURU_LOC.to_string(), "Progressive Hookshot".to_string());
        if skip {
            for (l, i) in crate::start_state::KAKARIKO_LOCATIONS.iter().zip(["Hover Boots", "Iron Boots"]) {
                seed.placements.insert(l.to_string(), i.to_string());
            }
        }
        seed
    }

    #[test]
    fn an_adult_start_with_the_sword_shuffled_gives_no_master_sword_and_equips_nothing() {
        let d: Data = Data::load().unwrap();
        for skip in [false, true] {
            let s: crate::settings::Settings = sworded("adult", skip, true);
            let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
            let seed: SeedFile = sword_free(&d, &s, skip);
            let mut o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(swords_in(&o), 0, "skip {skip}: {:?}", o.items);
            assert_eq!(equip_of(&o), vec![String::new()], "skip {skip}");
            assert_eq!(o.warp, Some(pair("Market_Adult", "LightPrelude")), "skip {skip}");
            crate::start_state::add_is_get(&mut o, |_| true);
            assert!(!o.flags.iter().any(|(n, _)| n == crate::master_sword::GOT), "skip {skip}: {:?}", o.flags);
        }
    }

    #[test]
    fn an_adult_start_with_the_sword_shuffled_onto_rauru_gives_and_equips_it_once() {
        let d: Data = Data::load().unwrap();
        let s: crate::settings::Settings = sworded("adult", false, true);
        let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        let mut seed: SeedFile = sword_free(&d, &s, false);
        seed.placements.insert(crate::story_skip::RAURU_LOC.to_string(), crate::master_sword::ITEM.to_string());
        let o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(swords_in(&o), 1, "{:?}", o.items);
        assert_eq!(equip_of(&o), vec![crate::master_sword::SWORD.to_string()]);
        assert_eq!(o.warp, Some(pair("Market_Adult", "LightPrelude")));
    }

    #[test]
    fn an_adult_start_with_the_sword_shuffled_onto_a_kakariko_skip_gives_and_equips_it_once() {
        let d: Data = Data::load().unwrap();
        let s: crate::settings::Settings = sworded("adult", true, true);
        let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        for l in crate::start_state::KAKARIKO_LOCATIONS {
            let mut seed: SeedFile = sword_free(&d, &s, true);
            seed.placements.insert(l.to_string(), crate::master_sword::ITEM.to_string());
            let o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(swords_in(&o), 1, "{l}: {:?}", o.items);
            assert_eq!(equip_of(&o), vec![crate::master_sword::SWORD.to_string()], "{l}");
        }
    }

    #[test]
    fn an_adult_start_without_the_sword_shuffle_still_gives_and_equips_the_master_sword() {
        let d: Data = Data::load().unwrap();
        for skip in [false, true] {
            let s: crate::settings::Settings = sworded("adult", skip, false);
            let p: crate::slice::support::Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
            let seed: SeedFile = sword_free(&d, &s, skip);
            let mut o: crate::start_state::Ops = start_state(&d, &seed, &p).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(swords_in(&o), 1, "skip {skip}: {:?}", o.items);
            assert_eq!(equip_of(&o), vec![crate::master_sword::SWORD.to_string()], "skip {skip}");
            crate::start_state::add_is_get(&mut o, |_| true);
            assert!(o.flags.iter().any(|(n, _)| n == crate::master_sword::GOT), "skip {skip}: {:?}", o.flags);
        }
    }

    #[test]
    fn a_child_start_is_the_same_with_the_sword_shuffle_on_or_off() {
        let d: Data = Data::load().unwrap();
        for skip in [false, true] {
            let on: crate::settings::Settings = sworded("child", skip, true);
            let off: crate::settings::Settings = sworded("child", skip, false);
            let seed: SeedFile = seed_of(&d, &on);
            let a: crate::start_state::Ops = start_state(&d, &seed, &plan(&on).unwrap()).unwrap_or_else(|e| panic!("{e}"));
            let b: crate::start_state::Ops = start_state(&d, &seed, &plan(&off).unwrap()).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(a, b, "skip {skip}");
            assert_eq!(a.warp, None, "skip {skip}");
            assert!(equip_of(&a).is_empty(), "skip {skip}: {:?}", a.strs);
            assert!(!a.flags.iter().any(|(n, _)| n == "Sequence_IsChildhood"), "skip {skip}");
        }
    }

    #[test]
    fn a_seed_file_with_an_unsettled_age_must_be_generated_again_before_a_build() {
        let s: crate::settings::Settings = aged("random", false);
        let seed: SeedFile = SeedFile::new("x", &s, "oot-remake:test", BM::new()).unwrap();
        let tmp: PB = std::env::temp_dir().join("ootrr-unsettled-age-test");
        let r: Res<Built> = build_data(Data::load().unwrap(), &seed, &tmp.join("no game"), &tmp.join("load"), "m", Host::Eden, &Extra::default(), None);
        let e: String = r.err().unwrap_or_else(|| panic!("the build was made")).to_string();
        assert!(e.contains("generate"), "{e}");
    }

    #[test]
    fn a_build_that_fails_after_its_files_are_written_leaves_the_mod_folder_as_it_found_it() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &crate::settings::Settings::default(), "late fail", &crate::slice::generate::GenOpts::default()).unwrap();
        let mut bad: SeedFile = g.seed_file.clone();
        bad.giver_test = Some(crate::giver_test::Mark { item: "No Such Item".to_string(), copies: BM::new() });
        let load: PB = std::env::temp_dir().join(format!("ootrr-late-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&load);
        let at: PB = load.join("m");
        let names = |p: &P| -> Vec<String> {
            let mut out: Vec<String> = std::fs::read_dir(p).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
            out.sort();
            out
        };
        let first: String = build_for(&bad, &root, &load, "m", Host::Longshot).err().unwrap_or_else(|| panic!("the build was made")).to_string();
        let fresh: Vec<String> = names(&at);
        let old: Pack = Pack::create_for(&load, TITLE_ID, "m", Host::Longshot).unwrap();
        let _ = std::fs::remove_dir_all(at.join("romfs"));
        old.write_romfs("Old/File.bin", b"old").unwrap();
        let second: String = build_for(&bad, &root, &load, "m", Host::Longshot).err().unwrap_or_else(|| panic!("the build was made")).to_string();
        let top: Vec<String> = names(&at);
        let inside: Vec<String> = names(&at.join("romfs"));
        let kept: Option<Vec<u8>> = std::fs::read(at.join("romfs").join("Old").join("File.bin")).ok();
        let _ = std::fs::remove_dir_all(&load);
        assert!(first.contains("No Such Item is not an item"), "{first}");
        assert!(second.contains("No Such Item is not an item"), "{second}");
        assert!(fresh.is_empty(), "a failed first build left {fresh:?} in the mod folder");
        assert_eq!(kept.as_deref(), Some(&b"old"[..]), "a failed build over an old mod left {top:?} with romfs {inside:?}");
        assert_eq!(inside, vec!["Old".to_string()]);
        assert_eq!(top, vec!["exefs".to_string(), "romfs".to_string()]);
    }

    #[test]
    fn a_file_staged_twice_by_the_build_hook_is_refused() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &crate::settings::Settings::default(), "twice hook", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = std::env::temp_dir().join("ootrr-twice-hook");
        let _ = std::fs::remove_dir_all(&load);
        let mut h = |_: &mut Romfs, _: &P, outs: &mut Vec<crate::staging::Out>| -> Res<()> {
            for z in [b"first".to_vec(), b"second".to_vec()] {
                outs.push(crate::staging::Out { path: "OotrrTest/twice.bin".to_string(), old: 0, new: z.len(), z });
            }
            Ok(())
        };
        let r: Res<Built> = build_for_with(&g.seed_file, &root, &load, "m", Host::Eden, Some(&mut h));
        let kept: Option<Vec<u8>> = r.as_ref().ok().and_then(|b| std::fs::read(b.root.join("romfs").join("OotrrTest").join("twice.bin")).ok());
        let _ = std::fs::remove_dir_all(&load);
        let e: String = r.err().unwrap_or_else(|| panic!("the build was made and kept only {:?}", kept.map(|b| String::from_utf8_lossy(&b).to_string()))).to_string();
        assert!(e.contains("OotrrTest/twice.bin is edited twice in the hook files"), "{e}");
    }

    #[test]
    fn a_resized_story_chest_joins_the_event_table_the_silver_rupee_chests_staged() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let tag: &'static str = crate::slice::silver::ROOMS[0].tag;
        let kids: Vec<(String, String)> = vec![(special::MORE[0].parent.to_string(), special::SMALL_BASE.to_string())];
        let mut outs: Vec<crate::staging::Out> = Vec::new();
        assert!(!merge_kids(&mut rf, &mut outs, &kids).unwrap());
        assert!(outs.is_empty());
        crate::slice::silver::stage(&mut rf, &mut outs, &BS::from([tag])).unwrap();
        assert!(merge_kids(&mut rf, &mut outs, &kids).unwrap());
        crate::staging::once("chest event", outs.iter().map(|o| o.path.as_str())).unwrap();
        let o: &crate::staging::Out = outs.iter().find(|o| o.path == crate::progressive::ANALYZED_TABLE).unwrap();
        let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        let id = |r: &Node| -> String { r.get("__RowId").and_then(|v| v.as_str()).unwrap_or("").to_string() };
        let rows: &[Node] = y.root.as_arr().unwrap();
        for z in [Size::Small, Size::Big] {
            let e: String = crate::slice::silver::event_name(tag, z);
            assert!(rows.iter().any(|r| id(r) == e), "{e}");
        }
        let parent: &Node = rows.iter().find(|r| id(r) == special::MORE[0].parent).unwrap();
        assert!(parent.get("ChildEventList").and_then(|c| c.as_arr()).unwrap().iter().any(|c| c.as_str() == Some(special::SMALL_BASE)));
    }

    #[test]
    fn a_pot_shuffle_and_no_heart_drops_build_spares_legacy_pots_while_cut_banc_hearts_runs() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set("shuffle_pots", crate::settings::Value::Str("all".to_string())).unwrap();
        s.set("no_heart_drops", crate::settings::Value::Bool(true)).unwrap();
        let opts: crate::slice::generate::GenOpts = crate::slice::generate::GenOpts {
            plando: vec![
                crate::slice::plando::parse("GC Near Bed Pot 2=Recovery Heart").unwrap(),
                crate::slice::plando::parse("Jabu Jabus Belly Barinade Pot 1=Recovery Heart").unwrap(),
            ],
            ..crate::slice::generate::GenOpts::default()
        };
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "cut banc test", &opts).unwrap();
        let load: PB = std::env::temp_dir().join(format!("ootrr-cut-banc-build-{}", std::process::id()));
        if load.exists() {
            std::fs::remove_dir_all(&load).unwrap();
        }
        let b: Built = build_for(&g.seed_file, &root, &load, "ootrr-cut-banc", Host::Longshot).unwrap();
        let built_romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let read_actors = |rf: &mut Romfs, banc: &str| -> Vec<Node> {
            let p: PB = built_romfs.join(crate::modpack::rel(banc).unwrap());
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&p).unwrap()).unwrap();
            let y: crate::byml::Byml = crate::byml::Byml::parse(&raw).unwrap();
            y.root.get("Actors").unwrap().as_arr().unwrap().to_vec()
        };
        let gc_actors: Vec<Node> = read_actors(&mut rf, "Banc/GoronCity/GoronCity_Child_Static.bcett.byml.zs");
        let legacy: &Node = gc_actors.iter().find(|a| crate::placement::hash_of(a) == Some(16954699510563627060)).unwrap();
        assert_eq!(
            legacy.get("Dynamic").and_then(|x| x.get(crate::difficulty::drops::DROP_ACTOR)).and_then(|x| x.as_str()),
            Some(crate::difficulty::drops::HEART_ACTOR)
        );
        let jabu_actors: Vec<Node> = read_actors(&mut rf, "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs");
        let barinade: [u64; 6] = [13226303525664955816, 17008314122241535243, 4451366174329825617, 5637390904733861408, 7236701055993128778, 8321479553829035058];
        for h in barinade {
            for target in [h, crate::pot_slice::twin::twin_hash(h)] {
                let a: &Node = jabu_actors.iter().find(|a| crate::placement::hash_of(a) == Some(target)).unwrap();
                assert_eq!(
                    a.get("Dynamic").and_then(|x| x.get(crate::difficulty::drops::DROP_ACTOR)).and_then(|x| x.as_str()),
                    Some(crate::difficulty::drops::RUPEE_ACTOR),
                    "barinade target {target} kept Obj_Heart"
                );
            }
        }
        let pick1: &Node = jabu_actors.iter().find(|a| crate::placement::hash_of(a) == Some(crate::pot_slice::twin::pick_hash(barinade[0]))).unwrap();
        assert_eq!(pick1.get("Gyaml").and_then(|x| x.as_str()), Some(crate::difficulty::drops::HEART_ACTOR));
        for banc in ["Banc/DreamWorld/GohmaStage_Static.bcett.byml.zs", "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs"] {
            let actors: Vec<Node> = read_actors(&mut rf, banc);
            let left: Vec<u64> = actors
                .iter()
                .filter(|a| !a.get("Gyaml").and_then(|x| x.as_str()).is_some_and(|g| g.contains("TreasureBox") || g.contains("TBox")))
                .filter(|a| a.get("Dynamic").and_then(|x| x.get(crate::difficulty::drops::DROP_ACTOR)).and_then(|x| x.as_str()) == Some(crate::difficulty::drops::HEART_ACTOR))
                .filter_map(crate::placement::hash_of)
                .collect();
            assert!(left.is_empty(), "{banc} kept Obj_Heart on {left:?}");
        }
        std::fs::remove_dir_all(&load).unwrap();
    }
}
