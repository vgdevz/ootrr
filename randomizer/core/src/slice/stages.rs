use std::collections::BTreeSet as BS;
use std::path::PathBuf as PB;

use crate::error::Res;
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::support::{Plan, Songs};
use crate::staging::Out;

pub struct Ctx<'a> {
    pub d: &'a Data,
    pub seed: &'a SeedFile,
    pub p: &'a Plan,
    pub roam: bool,
    pub keys: &'a [&'static str],
    pub hearts: &'a [(u64, Vec<String>)],
    pub marked: &'a BS<(crate::dungeon_grant::Kind, &'static str)>,
    pub silver: &'a BS<&'static str>,
    pub quiet: &'a [&'a str],
    pub work: &'a PB,
    pub pots: &'a [u64],
    pub scrub_jobs: &'a [crate::scrubs_b::Job],
    pub scrub_rows: usize,
    pub traps: &'a [u64],
}

pub type Stage = fn(&mut Romfs, &Ctx, &mut Vec<Out>) -> Res<()>;

pub const STAGES: [(&str, Stage); 47] = [
    ("boss heart chests", boss_hearts),
    ("trap chests", trap_chests),
    ("songs", songs),
    ("song models", song_models),
    ("hints", hints),
    ("dungeon item text", dungeon_text),
    ("scrub hint text", scrub_hints),
    ("fairy price text", fairy_text),
    ("fishing pond text", fishing_text),
    ("minigame prize text", prize_text),
    ("potion keeper text", potion_text),
    ("potion bug replay", potion_replay),
    ("silver rupee text", silver_text),
    ("boss souls", boss_souls),
    ("treasure chest game keys", crate::slice::tcg_keys::stage),
    ("bean seller text", bean_seller_text),
    ("silver rupee rooms", silver_rooms),
    ("pouch", pouch),
    ("bomb flowers", bomb_lift),
    ("elemental arrows", arrows),
    ("quiet bomb and arrow pickups", quiet_pickups),
    ("door fix", door_fix),
    ("no tutorials", no_tutorials),
    ("open door of time", door_open),
    ("master sword pedestal", pedestal),
    ("bombchu alley", bombchu),
    ("water temple gate", water_gate),
    ("lake hylia tree wall", lake_tree_wall),
    ("lake hylia letter spot", lake_letter),
    ("zora river front wall", zr_front_wall),
    ("crater sheik", crater_sheik),
    ("child temple walls", child_temple_walls),
    ("adult deku tree mouth", adult_deku_tree),
    ("adult bottom of the well", adult_well),
    ("water temple exit", water_temple_exit),
    ("medallion gate", medal_gate),
    ("fire temple gorons", fire_gorons),
    ("start reward and flags", start_reward),
    ("starting items", start_items),
    ("dpad items", dpad),
    ("pot rows", pot_rows),
    ("triforce hunt", triforce),
    ("start defaults", start_defaults),
    ("scrub rows", scrub_rows),
    ("debug location names", debug_names),
    ("threads of time keys", key_log),
    ("winter hyrule", winter),
];

fn triforce(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    match c.p.triforce {
        Some(h) => crate::triforce::stage(rf, h, c.work, more),
        None => Ok(()),
    }
}

fn winter(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.winter {
        crate::winter::stage(rf, more, c.work)?;
    }
    Ok(())
}

fn key_log(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    let mut kp: crate::key_log::Plan = crate::key_log::plan(c.d, c.seed, c.p.souls)?;
    kp.events = crate::quest_events::plan(c.p);
    kp.tcg = c.p.tcg_keys;
    kp.triforce = c.p.triforce.as_ref().map(|h| (h.goal, h.ganon));
    crate::key_log::stage(rf, more, &kp)
}

pub fn run(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    for (_, s) in STAGES {
        s(rf, c, more)?;
    }
    Ok(())
}

fn trap_chests(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::slice::trap_chests::stage(rf, more, c.work, c.traps)
}

fn boss_hearts(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if !c.hearts.is_empty() {
        more.extend(crate::boss_heart::stage(rf, c.d, c.hearts, true)?);
    }
    Ok(())
}

fn songs(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.songs != Songs::Off {
        more.push(crate::songs::stage(rf)?);
    }
    Ok(())
}

fn song_models(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.songs == Songs::Anywhere {
        more.extend(crate::song_models::stage(rf, c.p.harp_colors)?);
    }
    Ok(())
}

fn hints(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.hints || c.roam || c.p.npc.any() || !c.keys.is_empty() {
        more.extend(crate::hints::stage(rf, c.d, c.seed, c.p.hints, c.keys, &c.p.npc)?);
    }
    Ok(())
}

fn dungeon_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::dungeon_grant::stage_text(rf, more, c.marked)?;
    crate::dungeon_packs::stage_text(rf, more, &crate::dungeon_packs::placed(c.d, c.seed))?;
    if c.p.tcg_keys {
        crate::slice::tcg_keys::stage_key_text(rf, more)?;
    }
    Ok(())
}

fn scrub_hints(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::scrub_prices::stage_text(rf, c.d, c.seed, c.p.rewards.scrub_hint, c.scrub_jobs, more)
}

fn fairy_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::fairy_prices::stage_text(rf, c.p.rewards.fairy_prices, c.seed, more)
}

fn fishing_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.qol.any_fish {
        crate::qol::fishing::stage_text(rf, more)?;
    }
    Ok(())
}
fn prize_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::prize_text::stage_text(rf, c.d, c.p.rewards.prize_text, c.p.rewards.prize_reveal, c.p.qol.any_fish, &c.p.npc, c.seed, more)
}
fn potion_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::flow_extra::potion_line::stage_text(rf, c.work, more)
}

/// After the potion keeper text: both edit the keeper's texts, chained through `more`.
fn potion_replay(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.no_logic {
        crate::flow_extra::potion_replay::stage(rf, c.work, more)?;
    }
    Ok(())
}

fn boss_souls(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if !c.p.souls.on() && !c.p.enemy_souls {
        return Ok(());
    }
    let want: BS<&'static str> = crate::boss_souls::tbox::wanted(c.d, c.seed);
    crate::boss_souls::chest::stage_text(rf, more, &want)?;
    let start_souls: Vec<&'static crate::boss_souls::Boss> = if c.p.enemy_souls_mode.on() { crate::enemy_souls::starting_souls_for(&c.seed.seed, c.p.enemy_souls_mode, c.p.starting_enemy_souls) } else { Vec::new() };
    let start_flags: Vec<&str> = start_souls.iter().map(|b| b.flag).collect();
    crate::enemy_souls::flags::stage_mode(rf, more, c.p.enemy_souls_mode, &start_flags)?;
    if !c.p.souls.on() {
        return Ok(());
    }
    crate::boss_souls::room::stage(rf, more, c.work, c.p.souls)?;
    crate::boss_souls::ganon_door::stage(rf, more, c.p.souls)
}

fn silver_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::slice::silver::stage_text(rf, more, c.silver)
}

fn bean_seller_text(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::bean_text::stage(rf, c.d, c.seed, more)
}

fn silver_rooms(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::slice::silver_rooms::stage_rooms(rf, more, c.work, c.seed)
}

fn pouch(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.push(crate::dungeon_credit::stage_pouch(rf, c.roam)?);
    Ok(())
}

fn bomb_lift(rf: &mut Romfs, _: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.extend(crate::bomb_lift::stage(rf)?);
    Ok(())
}

fn arrows(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.extend(crate::arrow_gimmicks::stage(rf, c.p.arrows)?);
    Ok(())
}

fn quiet_pickups(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.extend(crate::bomb_pickup::stage_all(rf, c.quiet)?);
    Ok(())
}

fn door_fix(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.push(crate::door_gate::stage_flow(rf, &c.p.door)?);
    more.push(crate::door_gate::stage_river(rf)?);
    Ok(())
}

fn no_tutorials(rf: &mut Romfs, _: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.push(crate::no_tutorials::stage(rf)?);
    Ok(())
}

fn door_open(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.gates.door {
        more.extend(crate::door_open::stage_door(rf)?);
    } else {
        more.extend(crate::door_gate::stage_door(rf, &c.p.door)?);
    }
    if c.p.door.moat {
        crate::door_gate::stage_moat(rf, more, Some(c.work))?;
    } else {
        crate::door_gate::stage_escape_ocarina(rf, more, Some(c.work))?;
    }
    crate::door_gate::stage_escape(rf, more, Some(c.work), &c.p.door)?;
    Ok(())
}

fn bombchu(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::bombchu_open::stage(rf, more, c.work, c.p.bowl)
}

fn water_gate(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::water_gate::stage(rf, more, c.work)
}

fn lake_letter(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::lake_letter::stage(rf, more, c.work, c.seed)
}

fn lake_tree_wall(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::lake_tree_wall::stage(rf, more, c.work)
}

fn zr_front_wall(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::zr_front_wall::stage(rf, more, c.work)
}

fn crater_sheik(rf: &mut Romfs, _: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::crater_sheik::stage_module(rf, more)
}

fn child_temple_walls(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.blockages {
        crate::child_temple_walls::stage(rf, more, c.work)?;
    }
    Ok(())
}

fn adult_deku_tree(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.blockages {
        crate::adult_deku_tree::stage(rf, more, c.work)?;
    }
    Ok(())
}

fn adult_well(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.blockages {
        crate::adult_well::stage(rf, more, c.work)?;
    }
    Ok(())
}

fn water_temple_exit(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::water_temple_exit::stage(rf, more, c.work)
}

fn pedestal(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.extend(crate::door_open::stage_pedestal(rf, Some(c.work))?);
    Ok(())
}

fn fire_gorons(rf: &mut Romfs, _: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    more.extend(crate::fire_gorons::stage(rf)?);
    Ok(())
}

fn medal_gate(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.rewards.dungeon_rewards {
        crate::medal_gate::stage(rf, more, Some(c.work))?;
    } else {
        if c.p.prelude {
            crate::prelude_gate::stage(rf, more)?;
        }
        crate::medal_gate::stage_lacs(rf, more, Some(c.work))?;
    }
    crate::rainbow_bridge::stage(rf, more)?;
    Ok(())
}

fn start_reward(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    let reward: Option<&str> = crate::start_reward::pick(&c.seed.seed, c.p.start.reward).map(|(_, a)| a);
    let mut flags: Vec<(String, bool)> = c.p.start_flags();
    flags.extend(crate::no_tutorials::start_flags());
    let mut give: Vec<&str> = c.p.start.pouch.clone();
    if let Some(a) = reward {
        give.push(a);
    }
    if !give.is_empty() || !flags.is_empty() {
        more.push(crate::start_reward::stage_all(rf, &give, &flags)?);
    }
    Ok(())
}

fn start_items(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.first_pickups {
        crate::start_items::stage::stage_list(rf, more, &crate::first_pickups::bag_sets(&c.p.kit))?;
    }
    if c.p.full_wallet {
        crate::start_items::stage::stage_list(rf, more, &crate::full_wallet::start_sets(&c.p.kit))?;
    }
    crate::start_items::stage::stage(rf, more, &crate::giver_test::one(c.seed, &c.p.kit))
}

fn dpad(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    crate::start_items::dpad::stage(rf, more, &crate::start_items::dpad::actors(&[&c.p.kit], &c.p.start.pouch))?;
    Ok(())
}

fn pot_rows(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.drops.rocks != crate::slice::support::Mode::Off {
        more.push(crate::pot_slice::kf_ring::stage(rf)?);
    }
    crate::pot_slice::rows::stage(rf, more, c.pots)
}

fn start_defaults(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    let mut edits: Vec<crate::start_defaults::Edit> = crate::boss_kills::edits();
    edits.extend(crate::start_defaults::presets::chosen(&c.p.defaults())?);
    match c.p.lacs {
        Some(n) => crate::medal_gate::override_lacs(&mut edits, n),
        None => {
            edits.retain(|e| !matches!(e, crate::start_defaults::Edit::Exp(name, _) if name == crate::medal_gate::LACS_EXP));
            edits.push(crate::boss_kills::lacs());
        }
    }
    edits.extend(crate::gerudo_card::exps());
    edits.extend(crate::open_world::fortress::exps());
    edits.extend(crate::open_world::trade::edits());
    edits.extend(c.p.trials.edits());
    c.p.trials.stage(rf, more, c.work)?;
    match c.p.rainbow {
        Some(n) => edits.push(crate::rainbow_bridge::exp(n)),
        None => edits.push(crate::boss_kills::bridge()),
    }
    edits.extend(c.p.door.exps());
    if c.p.nocturne && !c.p.rewards.dungeon_rewards {
        edits.extend(crate::nocturne_gate::exp());
    }
    if c.p.prelude && !c.p.rewards.dungeon_rewards {
        edits.push(crate::prelude_gate::exp());
    }
    if c.p.qol.fast_session {
        edits.extend(crate::qol::skull_kid_session::defaults());
    }
    edits.push(crate::always::exp());
    edits.extend(c.p.skull_repeat.filter(|r| r.moved()).map(|r| r.exp()));
    edits.extend(c.p.bowl.exp());
    edits.extend(crate::trap_rooms::edits());
    edits.extend(crate::dungeon_scenes::edits());
    crate::start_defaults::stage(rf, more, &edits)
}

fn debug_names(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.p.debug_names {
        crate::debug_names::stage(rf, c.d, c.work, more)?;
    }
    Ok(())
}

fn scrub_rows(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    if c.scrub_rows == 0 {
        crate::scrubs_b::stage_rows(rf, c.scrub_jobs, more, true)?;
    }
    Ok(())
}
