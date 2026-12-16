use crate::error::{Error as E, Res};
use crate::settings::{Settings, Value};
use crate::slice::dungeon_items as di;
use crate::slice::pickups as pu;
use crate::start_reward::Reward;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Off,
    Overworld,
    Dungeons,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Vanilla,
    Dungeon,
    AnyDungeon,
    Anywhere,
    Overworld,
    Regional,
    Start,
    /// Ganon's Boss Key only: given by the Light Arrows cutscene (crate::lacs_key).
    Lacs,
    Triforce,
}

impl Keep {
    pub fn roams(self) -> bool {
        matches!(self, Keep::AnyDungeon | Keep::Anywhere | Keep::Overworld | Keep::Regional)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forest {
    Closed,
    Open,
}

pub const MIDO_WALL: &str = "KokiriForest_Npc_Kokiri_Mido_Child_Blocker";
pub const EXIT_WALL: &str = "KokiriForest_Npc_Kokiri_007_Child_Blocker_00";
pub const DOOR_OPENED: &str = "Market_Child_TimeTempleDoor_Opened";
pub const KAKARIKO: (&str, &str) = ("open_kakariko", "open");
pub const DUNGEON_REWARDS: &str = "shuffle_dungeon_rewards";
pub const DUNGEON_REWARD_CAT: &str = "dungeon_reward";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Songs {
    Off,
    Own,
    Anywhere,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub own_strict: Vec<(&'static str, &'static str)>,
    pub chests: Mode,
    pub keys: di::Keys,
    pub rewards: crate::flow_extra::Rewards,
    pub hearts: bool,
    pub world: pu::Free,
    pub songs: Songs,
    pub harp_colors: bool,
    pub hints: bool,
    pub fast: bool,
    pub chest_sizes: bool,
    pub intro: bool,
    pub start: crate::start_items::Start,
    pub gates: crate::open_world::Gates,
    pub excluded: Vec<String>,
    pub notes: Vec<String>,
    pub drops: crate::pot_slice::Drops,
    pub skulls: crate::slice::skulls::Mode,
    pub remake: bool,
    pub chus: bool,
    pub bowl: crate::bombchu_open::Bowl,
    pub bag: crate::bombchu_bag::Bag,
    pub chu_drops: bool,
    pub qol: crate::qol::Opts,
    pub treasure: bool,
    pub tcg_keys: bool,
    pub day_skulls: bool,
    pub kit: crate::start_items::Kit,
    pub open: crate::open_world::Opts,
    pub difficulty: crate::difficulty::Opts,
    pub npc: crate::npc_hints::Opts,
    /// crate::story_skip: Saria's gift, the child Temple of Time and the first sword draw.
    /// Always on; the field stays so the parts can be told apart in the build.
    pub story: bool,
    /// crate::story_skip dungeon endings.
    pub endings: bool,
    pub shops: crate::shops::Opts,
    pub bridge: bool,
    pub debug_names: bool,
    pub silver: bool,
    pub souls: crate::boss_souls::Mode,
    /// crate::medal_gate: Some(n) when the Light Arrows scene waits for n dungeon rewards.
    pub lacs: Option<crate::medal_gate::Goal>,
    /// crate::rainbow_bridge: Some(n) when the bridge waits for n dungeon rewards.
    pub rainbow: Option<crate::medal_gate::Goal>,
    pub triforce: Option<crate::triforce::Hunt>,
    pub trials: crate::ganon_trials::Trials,
    pub door: crate::door_gate::Opts,
    pub nocturne: bool,
    pub prelude: bool,
    /// Saria's Fairy Ocarina joins the pool (crate::slice::pick::OCARINAS).
    pub ocarinas: bool,
    /// The Kokiri Sword chest joins the pool (crate::slice::pick::SWORD).
    pub kokiri_sword: bool,
    pub master_sword: bool,
    pub child_wallet: bool,
    pub enemy_souls: bool,
    pub enemy_souls_mode: crate::enemy_souls::Mode,
    pub starting_enemy_souls: usize,
    pub sot_swap: bool,
    pub enhanced_camera: bool,
    pub grottos: bool,
    pub short: bool,
    pub first_pickups: bool,
    pub area_intros: bool,
    pub full_wallet: bool,
    pub trap_chests: bool,
    pub arrows: crate::arrow_gimmicks::Opts,
    pub age: crate::start_age::Age,
    /// logic_rules = no_logic: the fill ignores the logic (crate::slice::no_logic).
    pub no_logic: bool,
    /// crate::slice::no_logic::GUARD: with No Logic, reroll fills that lock an item behind itself.
    pub lockout_guard: bool,
    pub blockages: bool,
    pub winter: bool,
    /// crate::spawn: the seed rolls where a new save starts and where Navi's trip home leads.
    pub spawn: bool,
    pub places: crate::progression_places::Opts,
    pub skull_repeat: Option<crate::skull_repeat::Repeat>,
    pub rings: crate::key_rings::Opts,
}

pub use crate::slice::unsupported::not_yet;
#[cfg(test)]
use crate::slice::unsupported::{APPLIED, UNCHANGED};

pub fn show(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => s.clone(),
        Value::Int(n) => n.to_string(),
        Value::Set(x) => format!("[{}]", x.join(", ")),
    }
}

fn chest_mode(s: &Settings, bad: &mut Vec<String>) -> Mode {
    match s.text("shuffle_chests") {
        Ok("off") => Mode::Off,
        Ok("overworld") => Mode::Overworld,
        Ok("dungeons") => Mode::Dungeons,
        Ok("all") => Mode::All,
        Ok(v) => {
            bad.push(format!("shuffle_chests is {v}, which is not a known choice"));
            Mode::Off
        }
        Err(e) => {
            bad.push(e.to_string());
            Mode::Off
        }
    }
}

pub const STRICT_KEYS: [(&str, &str); 3] = [("fire_key_layout", "shuffled"), ("water_key_layout", "shuffled"), ("spirit_key_layout", "shuffled")];
pub const OWN_STRICT: [(&str, &str); 1] = [("spirit_key_layout", "shuffled")];
pub const FIRE_LOOP: (&str, &str) = ("fire_loop_door", "open");
pub const FIRE_LOOP_FLAG: &str = "IsChainLockDoorOpen.4189300454150217955";
pub const FIRE_SPARE_KEY: &str = "Fire Temple Highest Jail Chest";
/// The north door of the Water Temple (Boss Key side). The flag is the door's, and its two
/// chains remove themselves when they load with it set (DoorChainLock.root.ainb).
pub const WATER_NORTH: (&str, &str) = ("water_north_door", "open");
pub const WATER_NORTH_FLAG: &str = "IsChainLockDoorOpen.8936252369722474095";
pub const WATER_SPARE_KEY: &str = "Water Temple North Eye Switch Chest";
pub const WATER_NORTH_NOTE: &str = "The Water Temple north door, which leads to the Boss Key, starts unlocked. It takes the Longshot to reach it.";
/// The first key door of the Forest Temple (entrance room to the hall). With own dungeon keys it
/// starts unlocked and one Forest key leaves the pool, so no key has to sit in the First Room Chest.
pub const FOREST_FIRST: (&str, &str) = ("forest_first_door", "open");
pub const FOREST_FIRST_FLAG: &str = "IsChainLockDoorOpen.1163369963105284964";
pub const FOREST_SPARE_KEY: &str = "Forest Temple First Room Chest";
pub const FOREST_FIRST_NOTE: &str = "The first key door of the Forest Temple starts unlocked.";
pub const NO_AMMO_CHUS_NOTE: &str = "Bombchus in logic: Bombchus are not treated as free drops while No ammo drops is on, so logic does not expect Bombchus in place of Bombs.";
pub const OWN_KEYS: [(&str, &str); 4] = [OWN_STRICT[0], FIRE_LOOP, WATER_NORTH, FOREST_FIRST];
#[cfg(test)]
pub const NO_BAG: (&str, &str) = (crate::bombchu_bag::SETTING, "off");

impl Plan {
    pub fn keys_roam(&self) -> bool {
        self.keys.small.roams() || self.rings.dungeons()
    }

    pub fn fire_loop_open(&self) -> bool {
        self.keys.small == Keep::Dungeon
    }

    /// With keys that stay in the temple this door starts unlocked, so it can never take one.
    /// Keys in their vanilla chests stay four, own dungeon keys lose one (start_items::pool).
    pub fn water_north_open(&self) -> bool {
        matches!(self.keys.small, Keep::Dungeon | Keep::Vanilla)
    }

    /// Own dungeon keys, as for the Fire loop door: the Forest Temple's first key door starts unlocked.
    pub fn forest_first_open(&self) -> bool {
        self.keys.small == Keep::Dungeon
    }

    pub fn strict_layouts(&self) -> &[(&'static str, &'static str)] {
        match self.keys.small {
            Keep::Vanilla => &[],
            Keep::Dungeon => &self.own_strict,
            _ => &STRICT_KEYS,
        }
    }

    pub fn start_flags(&self) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = match self.gates.forest {
            Forest::Closed => Vec::new(),
            Forest::Open => vec![(MIDO_WALL.to_string(), false), (EXIT_WALL.to_string(), false)],
        };
        if self.gates.door {
            out.push((DOOR_OPENED.to_string(), true));
        }
        out.extend(di::start_flags(self));
        if self.fire_loop_open() {
            out.push((FIRE_LOOP_FLAG.to_string(), true));
        }
        if self.water_north_open() {
            out.push((WATER_NORTH_FLAG.to_string(), true));
        }
        if self.forest_first_open() {
            out.push((FOREST_FIRST_FLAG.to_string(), true));
        }
        if self.first_pickups {
            out.extend(crate::first_pickups::start_flags());
        }
        if self.area_intros {
            out.extend(crate::area_intros::start_flags());
        }
        out.extend(crate::qol::skip::start_flags(&self.qol));
        out
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = match self.gates.forest {
            Forest::Closed => Vec::new(),
            Forest::Open => vec![("open_forest", "open")],
        };
        if self.age == crate::start_age::Age::Adult {
            out.push((crate::start_age::SETTING, "adult"));
            out.push(("skip_reward_from_rauru", "free"));
        }
        if self.gates.door {
            out.push(("open_door_of_time", "open"));
        }
        out.extend(self.strict_layouts().iter().copied());
        if self.fire_loop_open() {
            out.push(FIRE_LOOP);
        }
        if self.water_north_open() {
            out.push(WATER_NORTH);
        }
        if self.forest_first_open() {
            out.push(FOREST_FIRST);
        }
        if self.chus && !self.difficulty.no_ammo {
            out.push((crate::slice::bombchus::LOGIC_KEY, "true"));
        }
        if self.difficulty.no_ammo {
            out.push((crate::difficulty::drops::LIMITED_AMMO, "true"));
        }
        if !self.bag.on() {
            out.push((crate::bombchu_bag::SETTING, self.bag.id()));
        }
        if self.bowl != crate::bombchu_open::Bowl::Vanilla {
            out.push((crate::bombchu_open::SETTING, self.bowl.id()));
        }
        if self.gates.kakariko {
            out.push(KAKARIKO);
        }
        if self.gates.zelda {
            out.push((crate::open_world::zelda::SKIP, "true"));
        }
        if self.no_logic {
            out.push((crate::slice::no_logic::LOGIC_KEY, "true"));
        }
        if self.blockages {
            out.push((crate::dungeon_blockages::LOGIC_KEY, "true"));
        }
        if self.rings.on() {
            out.push((crate::key_rings::LOGIC_KEY, crate::key_rings::LOGIC_ON));
        }
        out.extend(self.qol.logic());
        out.extend(self.open.logic());
        out.extend(crate::open_world::trade::LOGIC);
        if self.rewards.trade {
            out.push(crate::open_world::trade_shuffle::LOGIC);
        }
        out.extend(self.trials.logic());
        out.extend(self.arrows.logic());
        if self.tcg_keys {
            out.push(("shuffle_tcgkeys", "any"));
        }
        if self.skulls != crate::slice::skulls::Mode::Off {
            out.push((crate::slice::skull_rules::KEY, crate::slice::skull_rules::ON));
        }
        if self.drops.wild() {
            out.push((crate::pot_slice::rocks::KEY, crate::pot_slice::rocks::ON));
        }
        if self.drops.remake != Mode::Off {
            out.push((crate::pot_slice::remake::KEY, crate::pot_slice::remake::ON));
        }
        if self.drops.strict_logic() {
            out.push((crate::pot_slice::strict::LOGIC_KEY, crate::pot_slice::strict::ON));
        }
        if self.world.remake() {
            out.push((crate::spots::free::KEY, crate::spots::free::ON));
        }
        if self.shops.on() {
            out.push((crate::shops::door::LOGIC_KEY, "true"));
        }
        if self.souls.on() {
            out.push((crate::boss_souls::logic::KEY, self.souls.id()));
        }
        if self.difficulty.mix.on() {
            out.push((crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON));
        }
        if self.rewards.dungeon_rewards {
            out.push((crate::medal_gate::LOGIC_KEY, "true"));
        }
        if self.prelude {
            out.push((crate::prelude_gate::LOGIC_KEY, "true"));
        }
        if self.master_sword {
            out.push((crate::master_sword::SETTING, "true"));
        }
        if self.child_wallet {
            out.push((crate::child_wallet::LOGIC, "true"));
        }
        if self.enemy_souls_mode.on() {
            out.push((crate::enemy_souls::LOGIC, self.enemy_souls_mode.logic_val()));
        }
        if self.grottos {
            out.push((crate::grotto_shuffle::LOGIC_KEY, "true"));
        }
        if let Some(n) = self.lacs {
            out.extend(crate::medal_gate::lacs_goal_logic(n));
        }
        if let Some(n) = self.rainbow {
            out.extend(crate::rainbow_bridge::logic(n));
        }
        if let Some(h) = self.triforce {
            out.extend(h.logic());
        }
        out.extend(self.door.logic());
        if self.rewards.potion {
            out.push((crate::flow_extra::potion::KEY, crate::flow_extra::potion::ON));
        }
        if self.rewards.scrubs_b {
            out.push((crate::scrubs_b::logic::KEY, crate::scrubs_b::logic::ON));
        }
        if self.day_skulls {
            out.push((crate::slice::skull_day::KEY, crate::slice::skull_day::ON));
        }
        if let Some(r) = self.skull_repeat {
            out.extend(r.logic());
        }
        out
    }

    pub fn defaults(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = if self.gates.kakariko { vec![KAKARIKO] } else { Vec::new() };
        out.extend(self.open.defaults());
        if self.rewards.dungeon_rewards {
            out.push((crate::medal_gate::SETTING, "true"));
        }
        out
    }

    pub fn opening_step(&self) -> Option<&'static str> {
        match self.gates.forest {
            Forest::Open => Some(crate::start_defaults::opening::OPEN_STEP),
            _ => None,
        }
    }
}

pub(crate) fn toggle(s: &Settings, key: &str, bad: &mut Vec<String>) -> bool {
    s.flag(key).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    })
}

pub fn plan(s: &Settings) -> Res<Plan> {
    let forced: Option<Settings> = crate::start_age::open_forest(s)?;
    let s: &Settings = forced.as_ref().unwrap_or(s);
    let mut bad: Vec<String> = Vec::new();
    let mut noted: Vec<String> = Vec::new();
    crate::slice::unsupported::check(s, &mut bad, &mut noted);
    let chests: Mode = chest_mode(s, &mut bad);
    let world: pu::Free = pu::mode(s, &mut bad);
    let drops: crate::pot_slice::Drops = crate::pot_slice::plan::read(s, &mut bad);
    let mut keys: di::Keys = di::Keys::read(s, &mut bad);
    di::chest_guard(s, chests, [keys.small, keys.boss, keys.ganon, keys.map], &mut bad);
    let mut rewards: crate::flow_extra::Rewards = crate::flow_extra::Rewards::read(s, &mut bad);
    let hearts: bool = toggle(s, "shuffle_boss_hearts", &mut bad);
    let hints: bool = toggle(s, "gossip_hints", &mut bad);
    let fast: bool = toggle(s, "faster_chests", &mut bad);
    let intro: bool = toggle(s, "skip_intro", &mut bad);
    let start: crate::start_items::Start = crate::start_items::Start::read(s, &mut bad);
    let mut gates: crate::open_world::Gates = crate::open_world::Gates::read(s, &mut bad);
    let age: crate::start_age::Age = crate::start_age::read(s, &mut bad);
    let songs: Songs = crate::songs::mode(s, &mut bad);
    let harp_colors: bool = toggle(s, crate::song_models::SETTING, &mut bad);
    let chosen: Vec<String> = s.items("starting_items").map(|v| v.to_vec()).unwrap_or_default();
    let mut kit: crate::start_items::Kit = crate::start_items::read(s, &mut bad);
    // Settings that would hand out the same check twice.
    // Skip Zelda Meeting needs the forest open: its story state skips the Deku Tree quest past
    // Mido. The schema locks the skip off with a closed forest (the page greys it out and a
    // settings string decodes it as off); a value set directly is refused here, so no such seed
    // is made. The gate-only Kakariko gate goes with any forest.
    if gates.zelda && gates.forest != Forest::Open {
        bad.push(format!("skip_child_zelda is on while open_forest is {}, which cannot go together; set Kokiri Forest to Open or turn Skip Zelda Meeting off", s.text("open_forest").unwrap_or("closed")));
    }
    if gates.zelda && chosen.iter().any(|i| i == "zeldas_letter") {
        bad.push("starting_items includes zeldas_letter while skip_child_zelda is on, which takes the letter out of the game; drop one of them".to_string());
    }
    if gates.zelda && s.items("starting_songs").is_ok_and(|v| v.iter().any(|x| x == "zeldas_lullaby")) {
        bad.push("starting_songs includes zeldas_lullaby while skip_child_zelda is on, which already hands out that check at new game; drop one of them".to_string());
    }
    let skulls: crate::slice::skulls::Mode = crate::slice::skulls::mode(s, &mut bad);
    let remake: bool = chests != Mode::Off;
    let chus: bool = crate::slice::bombchus::mode(s, &mut bad);
    let bag: crate::bombchu_bag::Bag = crate::bombchu_bag::read(s, &mut bad);
    let bowl: crate::bombchu_open::Bowl = crate::bombchu_open::read(s, bag, &mut bad);
    let chu_drops: bool = toggle(s, crate::chu_drops::SETTING, &mut bad);
    let chest_sizes: bool = crate::chest_size::mode(s, &mut bad);
    let qol: crate::qol::Opts = crate::qol::read(s, &mut bad);
    let npc: crate::npc_hints::Opts = crate::npc_hints::read(s, gates.zelda, &mut bad);
    let (treasure, tcg_keys): (bool, bool) = crate::slice::treasure::mode(s, &mut bad);
    let day_skulls: bool = toggle(s, crate::slice::skull_day::SETTING, &mut bad);
    let open: crate::open_world::Opts = crate::open_world::read(s, &mut bad);
    let trials: crate::ganon_trials::Trials = crate::ganon_trials::read(s, &mut bad);
    let difficulty: crate::difficulty::Opts = crate::difficulty::read(s, &mut bad);
    if open.fortress == crate::open_world::Fortress::Open {
        crate::start_items::give::add(&mut kit, "gerudo_card");
    }
    rewards.read_merchants(s, open.beans, &mut bad);
    // Malon's gift is only shuffled with the NPC rewards.
    gates.egg &= rewards.on;
    // Always on in this randomizer, like the other cutscene skips (no setting).
    let story: bool = true;
    let endings: bool = true;
    let shops: crate::shops::Opts = crate::shops::plan::read(s, &mut bad);
    let bridge: bool = crate::deku_bridge::mode(s, &mut bad);
    let debug_names: bool = toggle(s, crate::debug_names::SETTING, &mut bad);
    let silver: bool = crate::slice::silver::mode(s, chests, qol.navi, &mut bad);
    let souls: crate::boss_souls::Mode = crate::boss_souls::mode(s, qol.navi, &mut bad);
    let lacs: Option<crate::medal_gate::Goal> = crate::medal_gate::read_lacs(s, keys.ganon, &mut bad);
    let rainbow: Option<crate::medal_gate::Goal> = crate::rainbow_bridge::read(s, &mut bad);
    let mut triforce: Option<crate::triforce::Hunt> = crate::triforce::read(s, &mut bad);
    match triforce.as_mut() {
        Some(h) => crate::triforce::settle(h, &mut keys.ganon, rainbow, lacs, &mut bad),
        None => crate::triforce::needs_hunt(rainbow, lacs, &mut bad),
    }
    let mut door: crate::door_gate::Opts = crate::door_gate::read(s, gates.door, &mut bad);
    let adult_door: bool = crate::start_age::adjust(age, &mut door, rewards.dungeon_rewards);
    let nocturne: bool = crate::nocturne_gate::read(s, &mut bad);
    let prelude: bool = crate::prelude_gate::read(s, &mut bad);
    let short: bool = true;
    let first_pickups: bool = s.flag(crate::first_pickups::SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    let area_intros: bool = s.flag(crate::area_intros::SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    let full_wallet: bool = s.flag(crate::full_wallet::SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    if lacs.is_some() && (!rewards.on || matches!(chests, Mode::Off | Mode::Overworld)) {
        bad.push(crate::lacs_key::NEEDS.to_string());
    }
    let ocarinas: bool = toggle(s, crate::slice::pick::OCARINAS, &mut bad);
    let kokiri_sword: bool = toggle(s, crate::slice::pick::SWORD, &mut bad);
    let master_sword: bool = toggle(s, crate::master_sword::SETTING, &mut bad);
    let child_wallet: bool = crate::child_wallet::read(s, &mut bad);
    let enemy_souls: bool = crate::enemy_souls::read(s, qol.navi, &mut bad);
    let enemy_souls_mode: crate::enemy_souls::Mode = crate::enemy_souls::read_mode(s, enemy_souls, &mut bad);
    let starting_enemy_souls: usize = crate::enemy_souls::read_start(s, enemy_souls_mode, &mut bad);
    let sot_swap: bool = toggle(s, crate::sot_swap::SETTING, &mut bad);
    let enhanced_camera: bool = toggle(s, crate::enhanced_camera::SETTING, &mut bad);
    let grottos: bool = toggle(s, crate::grotto_shuffle::SETTING, &mut bad);
    if let Err(e) = crate::boss_shuffle::read(s) {
        bad.push(e.to_string());
    }
    let trap_chests: bool = toggle(s, crate::frost::SETTING, &mut bad);
    let arrows: crate::arrow_gimmicks::Opts = crate::arrow_gimmicks::Opts { blue: toggle(s, crate::arrow_gimmicks::BLUE, &mut bad), sun: toggle(s, crate::arrow_gimmicks::SUN, &mut bad) };
    let no_logic: bool = crate::slice::no_logic::read(s, &mut bad);
    let lockout_guard: bool = no_logic && toggle(s, crate::slice::no_logic::GUARD, &mut bad);
    let blockages: bool = crate::dungeon_blockages::read(s, &mut bad);
    let winter: bool = toggle(s, crate::winter::SETTING, &mut bad);
    let spawn: bool = crate::spawn::read(s, &mut bad);
    // The schema locks the setting off without these two; a value set directly is refused here.
    if spawn && gates.forest != Forest::Open {
        bad.push(crate::spawn::NEEDS_FOREST.to_string());
    }
    if spawn && qol.navi != crate::qol::navi_return::Mode::Everywhere {
        bad.push(crate::spawn::NEEDS_NAVI.to_string());
    }
    let given: Vec<&'static str> = crate::start_age::gifts(age, &door, songs != Songs::Off, ocarinas && rewards.on, &mut kit);
    let excluded: Vec<String> = s.items("disabled_locations").map(|v| v.to_vec()).unwrap_or_default();
    let places: crate::progression_places::Opts = crate::progression_places::read(s, &mut bad);
    let skull_repeat: Option<crate::skull_repeat::Repeat> = crate::skull_repeat::read(s, &mut bad);
    let read_rings: crate::key_rings::Opts = crate::key_rings::read(s, &mut bad);
    let kept_rings: crate::key_rings::Opts = if tcg_keys { read_rings } else { read_rings.without(crate::key_rings::TCG.logic) };
    let rings: crate::key_rings::Opts = if keys.small == Keep::Vanilla { crate::key_rings::Opts::Off } else { kept_rings };
    if !bad.is_empty() {
        let lines: Vec<String> = bad.iter().map(|b| format!("  {b}")).collect();
        return Err(E::Msg(format!(
            "This build cannot apply these settings yet:\n{}",
            lines.join("\n")
        )));
    }
    let mut notes: Vec<String> = Vec::new();
    if !noted.is_empty() {
        notes.push(format!(
            "Not applied by this build, the game plays as unmodified: {}",
            noted.join(", ")
        ));
    }
    for (on, text) in [
        (hearts, "Boss Heart Containers are shuffled. Each becomes a chest."),
        (songs != Songs::Off, "Songs are shuffled. The song lessons are edited."),
        (world.on(), world.note().unwrap_or_default()),
        (fast, "Chest and item pickup scenes are sped up."),
        (true, crate::fire_gorons::NOTE),
        (true, crate::dungeon_scenes::NOTE),
        (true, crate::open_world::trade::NOTE),
        (true, crate::open_world::cucco_reset::NOTE),
        (true, crate::open_world::kokiri_gifts::NOTE),
        (intro, "The new game intro is skipped. The opening movie and the wake up scene are bypassed, and the harmless first-visit scenes of the areas are marked as played."),
        (start.reward != Reward::Off, "You start the game with one random Stone or Medallion."),
        (!start.pouch.is_empty(), "The ticked Kokiri Sword, Deku Shield or Slingshot is added to the pouch when a new game starts. A ticked Big or Biggest Bullet Bag brings the Slingshot with it."),
        (matches!(keys.small, Keep::Dungeon | Keep::Vanilla), WATER_NORTH_NOTE),
        (keys.small == Keep::Dungeon, FOREST_FIRST_NOTE),
        (keys.small.roams(), "Small keys can be found in other dungeons or outside them. A chest key is counted for the dungeon it belongs to and the chest says which."),
        (gates.forest != Forest::Closed, "Kokiri Forest starts open. The blocker walls are switched off when a new game starts."),
        (gates.zelda, crate::open_world::zelda::SKIP_NOTE),
        (gates.kakariko && !gates.zelda, crate::open_world::zelda::GATE_NOTE),
        (gates.egg, crate::open_world::zelda::EGG_NOTE),
        (gates.door, "The Door of Time starts open. The Temple of Time logic is edited so the door is always open and the Master Sword can be drawn without the Door of Time quest, and the door's opened flag is set when a new game starts, so the Ocarina and the Song of Time are not needed to reach the Master Sword. The quest itself is left alone, so Zelda's escape and the Song of Time stay checks, and the adult pedestal works before the Forest Sage so you can return to childhood at any time."),
        (gates.forest == Forest::Open, "The Deku Tree quest starts at the step Mido normally sets when he steps aside (Meet_DekuTree Step03), so the Kokiri Shop shows its later stock."),
        (gates.forest == Forest::Open, crate::open_world::kokiri::NOTE),
        (gates.forest == Forest::Open, crate::story_skip::NOTE_DEKU),
        (story, crate::story_skip::NOTE),
        (endings, crate::story_skip::NOTE_ENDINGS),
        (hints, "Gossip stones give hints. Their text is replaced in every language."),
        (rewards.extra, "Kak 20 Gold Skulltula Reward, DMT Biggoron and GC Medigoron are shuffled with structural event edits."),
        (rewards.trade, crate::open_world::trade_shuffle::NOTE),
        (rewards.cows, crate::flow_extra::cows::NOTE),
        (rewards.cows_other, crate::flow_extra::cows::NOTE_OTHER),
        (rewards.frog_songs, crate::flow_extra::frogs::SONGS_NOTE),
        (rewards.frog_bug, crate::flow_extra::frogs::BUG_NOTE),
        (rewards.potion, crate::flow_extra::potion::NOTE),
        (day_skulls, crate::slice::skull_day::NOTE),
    ] {
        if on {
            notes.push(text.to_string());
        }
    }
    if gates.kakariko {
        notes.push(crate::start_defaults::presets::note(KAKARIKO.0, KAKARIKO.1)?);
    }
    notes.extend(di::notes(keys.boss, keys.ganon, keys.map));
    notes.extend(drops.notes());
    if skulls != crate::slice::skulls::Mode::Off {
        notes.push(crate::slice::skulls::NOTE.to_string());
    }
    if world.on() || drops.any() || skulls != crate::slice::skulls::Mode::Off {
        notes.push(crate::slice::key_spots::NOTE.to_string());
    }
    if drops.pots != Mode::Off {
        notes.push(crate::slice::key_spots::LOST.to_string());
    }
    if rewards.scrubs {
        notes.push(crate::scrubs_a::NOTE.to_string());
    }
    if rewards.scrubs_b {
        notes.push(crate::scrubs_b::NOTE.to_string());
    }
    if remake {
        notes.push(crate::slice::remake_chests::NOTE.to_string());
    }

    if chus && !difficulty.no_ammo {
        notes.push(crate::slice::bombchus::NOTE.to_string());
    } else if chus {
        notes.push(NO_AMMO_CHUS_NOTE.to_string());
    }
    if chest_sizes {
        notes.push(crate::chest_size::NOTE.to_string());
    }
    notes.extend(qol.notes());
    notes.extend(crate::npc_hints::note(&npc));
    notes.extend(kit.notes.iter().cloned());
    if treasure {
        notes.push(crate::slice::treasure::NOTE.to_string());
    }
    if tcg_keys {
        notes.push(crate::slice::tcg_keys::NOTE.to_string());
    }
    notes.extend(open.notes()?);
    notes.extend(difficulty.notes());
    if bridge {
        notes.push(crate::deku_bridge::NOTE.to_string());
    }
    if debug_names {
        notes.push(crate::debug_names::NOTE.to_string());
    }
    notes.extend(shops.notes());
    if silver {
        notes.push(crate::slice::silver::NOTE.to_string());
    }
    if souls.dungeons() {
        notes.push(crate::boss_souls::NOTE.to_string());
    }
    if souls.ganon() {
        notes.push(crate::boss_souls::GANON_NOTE.to_string());
    }
    if let Some(h) = triforce {
        notes.push(h.note());
    }
    if rainbow.is_some() {
        notes.push(crate::rainbow_bridge::note(s).to_string());
    }
    notes.extend(door.notes());
    notes.push(crate::bombchu_open::NOTE.to_string());
    notes.push(bowl.note().to_string());
    if chu_drops && !difficulty.no_ammo {
        notes.push(crate::chu_drops::NOTE.to_string());
    }
    notes.push(crate::water_gate::NOTE.to_string());
    notes.push(crate::lake_tree_wall::NOTE.to_string());
    notes.push(crate::zr_front_wall::NOTE.to_string());
    notes.push(crate::water_temple_exit::NOTE.to_string());
    if no_logic {
        notes.push(crate::slice::no_logic::NOTE.to_string());
        notes.push(crate::flow_extra::potion_replay::NOTE.to_string());
    }
    if lockout_guard {
        notes.push(crate::slice::no_logic::GUARD_NOTE.to_string());
    }
    if blockages {
        notes.push(crate::adult_deku_tree::NOTE.to_string());
        notes.push(crate::adult_well::NOTE.to_string());
        notes.push(crate::child_temple_walls::NOTE.to_string());
    }
    if spawn {
        notes.push(crate::spawn::NOTE.to_string());
    }
    if short {
        notes.push(crate::short_get::NOTE.to_string());
    }
    if first_pickups {
        notes.push(crate::first_pickups::NOTE.to_string());
    }
    if area_intros {
        notes.push(crate::area_intros::NOTE.to_string());
    }
    if full_wallet {
        notes.push(if child_wallet { crate::full_wallet::NOTE_CHILD } else { crate::full_wallet::NOTE }.to_string());
    }
    notes.extend(crate::enemy_souls::notes_mode(enemy_souls_mode));
    if master_sword {
        notes.push(crate::master_sword::NOTE.to_string());
    }
    if sot_swap {
        notes.push(crate::sot_swap::NOTE.to_string());
    }
    if enhanced_camera {
        notes.push(crate::enhanced_camera::NOTE.to_string());
    }
    if skull_repeat.is_some_and(|r| r.moved()) {
        notes.push(crate::skull_repeat::NOTE.to_string());
    }
    if lacs.is_some() {
        notes.push(crate::lacs_key::NOTE.to_string());
        notes.push(crate::medal_gate::LACS_NOTE.to_string());
    }
    if age == crate::start_age::Age::Adult {
        notes.push(if master_sword { crate::start_age::NO_SWORD_NOTE } else { crate::start_age::NOTE }.to_string());
    }
    if adult_door {
        notes.push(crate::start_age::DOOR_NOTE.to_string());
    }
    if age == crate::start_age::Age::Adult {
        notes.push(crate::start_age::FOREST_NOTE.to_string());
    }
    notes.extend(given.iter().map(|n| n.to_string()));
    let own_strict: Vec<(&'static str, &'static str)> = if matches!(chests, Mode::Dungeons | Mode::All) { OWN_STRICT.to_vec() } else { Vec::new() };
    Ok(Plan { own_strict, chests, keys, rewards, hearts, world, songs, harp_colors, hints, fast, chest_sizes, intro, start, gates, excluded, notes, drops, skulls, remake, chus, bowl, bag, chu_drops, qol, treasure, tcg_keys, day_skulls, kit, open, npc, shops, bridge, debug_names, silver, souls, lacs, rainbow, triforce, trials, door, nocturne, prelude, short, first_pickups, area_intros, full_wallet, story, endings, ocarinas, kokiri_sword, master_sword, child_wallet, enemy_souls, enemy_souls_mode, starting_enemy_souls, sot_swap, enhanced_camera, grottos, difficulty, trap_chests, arrows, places, no_logic, lockout_guard, blockages, winter, spawn, skull_repeat, rings, age })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_accepted_and_noted() {
        let p: Plan = plan(&Settings::default()).unwrap();
        assert_eq!(p.chests, Mode::All);
        assert_eq!(p.keys.small, Keep::Dungeon);
        assert_eq!(p.keys.map, Keep::Dungeon);
        assert!(p.intro);
        assert!(p.story && p.endings);
        assert_eq!(p.notes.len(), 36);
        assert!(p.notes.iter().any(|n| n == crate::water_temple_exit::NOTE), "the Water Temple exit is always on");
        assert!(p.notes.iter().any(|n| n == crate::open_world::kokiri_gifts::NOTE), "the Kokiri chores are always open");
        assert!(p.notes.iter().any(|n| n == crate::chu_drops::NOTE), "Bombchu drops are always on");
        assert!(p.notes.iter().any(|n| n == crate::lake_tree_wall::NOTE));
        assert!(p.notes.iter().any(|n| n == crate::zr_front_wall::NOTE));
        assert!(p.notes.iter().any(|n| n == crate::qol::gear_cycle::NOTE), "the gear cycle is always on");
        assert!(p.short && p.notes.iter().any(|n| n == crate::short_get::NOTE));
        assert!(!p.notes.iter().any(|n| n == crate::deku_bridge::NOTE));
        assert!(p.remake && p.hearts && p.rewards.extra);
        assert_eq!(p.world, crate::slice::pickups::Free::Pieces);
        assert!(p.notes.iter().any(|n| n.contains("world clock runs from the start")));
        assert_eq!(p.open, crate::open_world::Opts { time: true, epona: true, ..crate::open_world::Opts::default() });
        assert!(!p.gates.door);
        // The default bridge (vanilla) plays as the unmodified game, so it is listed as not applied.
        assert!(p.notes.iter().any(|n| n.contains("bridge=vanilla")));
        assert_eq!(p.rainbow, None);
        assert!(p.notes.iter().any(|n| n.contains("intro is skipped")));
        assert!(!p.notes.iter().any(|n| n.contains("Door of Time starts open")));
        assert!(!p.notes.iter().any(|n| n.contains("Kakariko gate starts open")));
    }

    #[test]
    fn the_first_pickup_setting_is_off_by_default_and_writes_the_start_flags_when_on() {
        let off: Plan = plan(&Settings::default()).unwrap();
        assert!(!off.first_pickups);
        assert!(!off.notes.iter().any(|n| n == crate::first_pickups::NOTE));
        assert!(!off.start_flags().iter().any(|(n, _)| n.starts_with(crate::first_pickups::PREFIX)));
        let mut s: Settings = Settings::default();
        s.set(crate::first_pickups::SETTING, Value::Bool(true)).unwrap();
        let on: Plan = plan(&s).unwrap();
        assert!(on.first_pickups && on.notes.iter().any(|n| n == crate::first_pickups::NOTE));
        let f: Vec<(String, bool)> = on.start_flags();
        for x in crate::first_pickups::start_flags() {
            assert!(f.contains(&x), "{x:?}");
        }
        assert_eq!(f.len(), off.start_flags().len() + crate::first_pickups::PICKUPS.len());
    }

    #[test]
    fn the_area_intro_setting_is_off_by_default_and_writes_the_start_flags_when_on() {
        let off: Plan = plan(&Settings::default()).unwrap();
        assert!(!off.area_intros);
        assert!(!off.notes.iter().any(|n| n == crate::area_intros::NOTE));
        assert!(!off.start_flags().iter().any(|(n, _)| n.starts_with(crate::area_intros::VISIT) || n.contains("Goto_")));
        let mut s: Settings = Settings::default();
        s.set(crate::area_intros::SETTING, Value::Bool(true)).unwrap();
        let on: Plan = plan(&s).unwrap();
        assert!(on.area_intros && on.notes.iter().any(|n| n == crate::area_intros::NOTE));
        let f: Vec<(String, bool)> = on.start_flags();
        let want: Vec<(String, bool)> = crate::area_intros::start_flags();
        for x in &want {
            assert!(f.contains(x), "{x:?}");
        }
        assert_eq!(f.len(), off.start_flags().len() + want.len());
    }

    #[test]
    fn the_kakariko_setting_becomes_logic_values_and_a_note() {
        let mut s: Settings = Settings::default();
        s.set("open_door_of_time", Value::Bool(false)).unwrap();
        s.set("open_forest", Value::s("open")).unwrap();
        s.set("open_kakariko", Value::s("open")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.gates.kakariko && !p.gates.zelda);
        assert_eq!(p.logic(), [&[("open_forest", "open")][..], &OWN_KEYS, &[NO_BAG, ("open_kakariko", "open"), (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(p.notes.iter().any(|n| n == crate::open_world::zelda::GATE_NOTE));
        s.set(crate::open_world::zelda::SKIP, Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.gates.kakariko && p.gates.zelda);
        assert_eq!(p.logic(), [&[("open_forest", "open")][..], &OWN_KEYS, &[NO_BAG, ("open_kakariko", "open"), ("skip_child_zelda", "true"), (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(p.notes.iter().any(|n| n == crate::open_world::zelda::SKIP_NOTE) && !p.notes.iter().any(|n| n == crate::open_world::zelda::GATE_NOTE));
        s.set(crate::open_world::zelda::SKIP, Value::Bool(false)).unwrap();
        assert_eq!(p.start_flags(), vec![(MIDO_WALL.to_string(), false), (EXIT_WALL.to_string(), false), (FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)]);
        s.set("open_kakariko", Value::s("closed")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(!p.gates.kakariko);
        assert_eq!(p.logic(), [&[("open_forest", "open")][..], &OWN_KEYS, &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(!p.notes.iter().any(|n| n.contains("Kakariko") && n != crate::open_world::cucco_reset::NOTE), "only the always-on Cucco note may name Kakariko");
    }

    #[test]
    fn vanilla_keys_and_chest_modes_are_honored() {
        let mut s: Settings = Settings::default();
        s.set("shuffle_smallkeys", Value::s("vanilla")).unwrap();
        s.set("shuffle_chests", Value::s("dungeons")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.keys.small, Keep::Vanilla);
        assert_eq!(p.chests, Mode::Dungeons);
    }

    #[test]
    fn every_setting_flagged_as_not_yet_is_refused_at_a_non_default_value() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        let ids: Vec<&str> = UNCHANGED.iter().copied().filter(|i| not_yet(i)).collect();
        assert_eq!(ids.len(), UNCHANGED.len() - APPLIED.len());
        assert!(!not_yet("bridge_medallions") && not_yet("ganon_bosskey_medallions"));
        assert!(APPLIED.iter().all(|i| !not_yet(i)));
        assert!(!not_yet("shuffle_chests"));
        for id in ids {
            let st: &crate::settings::Setting = sch.get(id).unwrap_or_else(|| panic!("no setting {id}"));
            let alt: Value = match &st.default {
                Value::Bool(b) => Value::Bool(!b),
                Value::Str(d) => Value::s(&st.choices.iter().find(|c| &c.id != d).unwrap().id),
                Value::Int(n) => Value::Int(if *n < st.max { n + 1 } else { n - 1 }),
                Value::Set(_) => panic!("{id} is a set"),
            };
            let mut s: Settings = Settings::default();
            s.set(id, alt).unwrap();
            let e: String = plan(&s).err().unwrap_or_else(|| panic!("{id} was accepted")).to_string();
            assert!(e.contains(&format!("{id} is")), "{id}: {e}");
        }
    }

    #[test]
    fn unsupported_values_are_named_not_ignored() {
        let mut s: Settings = Settings::default();
        s.set("shuffle_scrubs", Value::s("low")).unwrap();
        s.set("shuffle_smallkeys", Value::s("remove")).unwrap();
        s.set("bridge", Value::s("stones")).unwrap();
        s.set("starting_hearts", Value::Int(5)).unwrap();
        let e: String = plan(&s).err().unwrap().to_string();
        assert!(e.contains("shuffle_scrubs is low"));
        assert!(e.contains("shuffle_smallkeys is remove"));
        assert!(e.contains("bridge is stones"));
        assert!(!e.contains("starting_hearts"));
    }

    #[test]
    fn the_bridge_note_is_the_open_note_only_for_the_open_value() {
        let mut s: Settings = Settings::default();
        s.set(crate::rainbow_bridge::SETTING, Value::s(crate::rainbow_bridge::OPEN)).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.notes.iter().any(|n| n == crate::rainbow_bridge::OPEN_NOTE));
        assert!(!p.notes.iter().any(|n| n == crate::rainbow_bridge::NOTE));
        let cases: [(&str, &str, i64); 3] = [
            (crate::rainbow_bridge::VALUE, crate::rainbow_bridge::REWARDS, 3),
            (crate::rainbow_bridge::VALUE, crate::rainbow_bridge::REWARDS, 0),
            (crate::rainbow_bridge::MEDALLIONS_VALUE, crate::rainbow_bridge::MEDALLIONS, 0),
        ];
        for (v, k, n) in cases {
            let mut t: Settings = Settings::default();
            t.set(crate::rainbow_bridge::SETTING, Value::s(v)).unwrap();
            t.set(k, Value::Int(n)).unwrap();
            let q: Plan = plan(&t).unwrap();
            assert!(q.notes.iter().any(|x| x == crate::rainbow_bridge::NOTE), "{v} {n}");
            assert!(!q.notes.iter().any(|x| x == crate::rainbow_bridge::OPEN_NOTE), "{v} {n}");
        }
    }

    #[test]
    fn small_keys_can_roam_and_the_logic_is_told_to_count_them_strictly() {
        let mut s: Settings = Settings::default();
        s.set("open_door_of_time", Value::Bool(false)).unwrap();
        s.set("open_kakariko", Value::s("closed")).unwrap();
        s.set("open_forest", Value::s("closed")).unwrap();
        assert!(!plan(&s).unwrap().keys_roam());
        assert_eq!(plan(&s).unwrap().logic(), [&OWN_KEYS[..], &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        for v in ["any_dungeon", "keysanity"] {
            s.set("shuffle_smallkeys", Value::s(v)).unwrap();
            let p: Plan = plan(&s).unwrap();
            assert!(p.keys_roam());
            assert_eq!(p.logic().len(), 6);
            assert!(!p.logic().contains(&FOREST_FIRST) && !p.start_flags().iter().any(|(f, _)| f == FOREST_FIRST_FLAG));
            assert!(p.logic().iter().filter(|(k, _)| *k != crate::open_world::EPONA && *k != crate::open_world::trade::LOGIC[0].0 && *k != NO_BAG.0).all(|(k, v)| k.ends_with("_key_layout") && *v == "shuffled"));
            assert!(p.notes.iter().any(|n| n.contains("Small keys can be found")));
            assert!(!p.start_flags().iter().any(|(f, _)| f == WATER_NORTH_FLAG));
            assert!(!p.notes.iter().any(|n| n == WATER_NORTH_NOTE));
        }
        s.set("shuffle_smallkeys", Value::s("vanilla")).unwrap();
        assert!(plan(&s).unwrap().strict_layouts().is_empty());
        assert!(!plan(&s).unwrap().logic().iter().any(|(k, _)| k.ends_with("_key_layout")));
        let v: Plan = plan(&s).unwrap();
        assert!(v.logic().contains(&WATER_NORTH) && !v.logic().contains(&FIRE_LOOP) && !v.logic().contains(&FOREST_FIRST));
        assert!(!v.start_flags().iter().any(|(f, _)| f == FOREST_FIRST_FLAG));
        assert!(v.start_flags().contains(&(WATER_NORTH_FLAG.to_string(), true)));
        assert!(v.notes.iter().any(|n| n == WATER_NORTH_NOTE));
        s.set("shuffle_smallkeys", Value::s("overworld")).unwrap();
        assert!(plan(&s).is_err());
        s.set("shuffle_smallkeys", Value::s("dungeon")).unwrap();
        s.set("shuffle_ganon_bosskey", Value::s("medallions")).unwrap();
        assert!(plan(&s).err().unwrap().to_string().contains("shuffle_ganon_bosskey is medallions"));
    }

    #[test]
    fn the_door_of_time_setting_becomes_a_start_flag_and_a_logic_value() {
        let mut s: Settings = Settings::default();
        s.set("open_kakariko", Value::s("closed")).unwrap();
        s.set("open_forest", Value::s("closed")).unwrap();
        assert!(!plan(&s).unwrap().gates.door);
        s.set("open_door_of_time", Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.start_flags(), vec![(DOOR_OPENED.to_string(), true), (FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)]);
        assert_eq!(p.logic(), [&[("open_door_of_time", "open")][..], &OWN_KEYS, &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(p.notes.iter().any(|n| n.contains("Door of Time starts open")));
        s.set("open_door_of_time", Value::Bool(false)).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.start_flags(), vec![(FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)]);
        assert_eq!(p.logic(), [&OWN_KEYS[..], &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(!p.notes.iter().any(|n| n.contains("Door of Time starts open")));
    }

    #[test]
    fn skipping_the_zelda_meeting_needs_an_open_forest() {
        let skip: &str = crate::open_world::zelda::SKIP;
        let mut s: Settings = Settings::default();
        s.set("open_forest", Value::s("open")).unwrap();
        s.set(skip, Value::Bool(true)).unwrap();
        assert!(plan(&s).unwrap().gates.zelda);
        s.set("open_forest", Value::s("closed")).unwrap();
        // A seed is never made from both.
        let e: String = plan(&s).err().unwrap().to_string();
        assert!(e.contains("skip_child_zelda is on while open_forest is closed"), "{e}");
        // A closed forest locks the skip off: the page greys it out and a string reads off.
        assert!(!s.is_enabled(skip));
        let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
        assert_eq!(back.get(skip), Some(&Value::Bool(false)));
        assert!(!plan(&back).unwrap().gates.zelda);
    }

    #[test]
    fn the_gate_only_kakariko_goes_with_a_closed_forest() {
        let mut s: Settings = Settings::default();
        s.set("open_forest", Value::s("closed")).unwrap();
        s.set("open_kakariko", Value::s("open")).unwrap();
        assert!(s.is_enabled("open_kakariko"));
        let p: Plan = plan(&s).unwrap();
        assert!(p.gates.kakariko && !p.gates.zelda);
        // Only the guard's flag: no story state, no given checks.
        assert!(crate::slice::edit::skipped_locations(&p).is_empty());
        assert_eq!(p.defaults()[0], KAKARIKO);
    }

    #[test]
    fn skipping_the_zelda_meeting_locks_the_gate_open_and_the_egg_unshuffled() {
        let skip: &str = crate::open_world::zelda::SKIP;
        let egg: &str = crate::open_world::zelda::EGG;
        let mut s: Settings = Settings::default();
        s.set("open_forest", Value::s("open")).unwrap();
        s.set(egg, Value::Bool(true)).unwrap();
        assert!(plan(&s).unwrap().gates.egg);
        s.set(skip, Value::Bool(true)).unwrap();
        assert!(!s.is_enabled(egg));
        let back: Settings = Settings::decode(&s.encode().unwrap()).unwrap().settings;
        assert_eq!(back.get(egg), Some(&Value::Bool(false)));
        let p: Plan = plan(&s).unwrap();
        assert!(p.gates.kakariko && p.gates.zelda && !p.gates.egg);
        assert_eq!(crate::slice::edit::skipped_locations(&p), crate::start_state::KAKARIKO_LOCATIONS.to_vec());
    }

    #[test]
    fn an_open_forest_with_a_closed_kakariko_gate_is_accepted() {
        let mut s: Settings = Settings::default();
        s.set("open_forest", Value::s("open")).unwrap();
        assert_eq!(s.text("open_kakariko").unwrap(), "closed");
        let p: Plan = plan(&s).unwrap();
        assert!(!p.gates.kakariko && p.gates.forest == Forest::Open);
    }

    #[test]
    fn starting_with_zeldas_letter_next_to_an_open_kakariko_is_refused() {
        let mut s: Settings = Settings::default();
        s.set("open_forest", Value::s("open")).unwrap();
        s.set(crate::open_world::zelda::SKIP, Value::Bool(true)).unwrap();
        s.set("starting_items", Value::set(&["zeldas_letter"])).unwrap();
        let e: String = plan(&s).unwrap_err().to_string();
        assert!(e.contains("zeldas_letter while skip_child_zelda"), "{e}");
    }

    #[test]
    fn the_forest_setting_becomes_start_flags_and_a_logic_value() {
        let mut s: Settings = Settings::default();
        s.set("open_door_of_time", Value::Bool(false)).unwrap();
        s.set("open_kakariko", Value::s("closed")).unwrap();
        s.set("open_forest", Value::s("closed")).unwrap();
        assert_eq!(plan(&s).unwrap().start_flags(), vec![(FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)]);
        s.set("open_forest", Value::s("open")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.start_flags().len(), 5);
        assert_eq!(p.logic(), [&[("open_forest", "open")][..], &OWN_KEYS, &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(p.notes.iter().any(|n| n.contains("Kokiri Forest starts open")));
    }

    #[test]
    fn the_kakariko_gate_is_vanilla_by_default_and_open_becomes_a_default_edit_and_a_logic_value() {
        let mut s: Settings = Settings::default();
        assert_eq!(s.text("open_kakariko").unwrap(), "closed");
        let p: Plan = plan(&s).unwrap();
        assert!(!p.gates.kakariko && p.defaults() == vec![(crate::open_world::TIME, "true")] && p.logic() == [&OWN_KEYS[..], &[NO_BAG, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(!p.notes.iter().any(|n| n.contains("open_kakariko")));
        s.set("open_forest", Value::s("open")).unwrap();
        s.set("open_kakariko", Value::s("open")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.gates.kakariko);
        assert_eq!(p.defaults(), vec![KAKARIKO, (crate::open_world::TIME, "true"), ("open_forest", "open")]);
        assert_eq!(p.logic(), [&[("open_forest", "open")][..], &OWN_KEYS, &[NO_BAG, KAKARIKO, (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]]].concat());
        assert!(p.notes.iter().any(|n| n.contains("Death Mountain starts open") && n.contains("Mask Shop")));
        assert_eq!(p.start_flags(), vec![(MIDO_WALL.to_string(), false), (EXIT_WALL.to_string(), false), (FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)]);
        s.set("open_kakariko", Value::s("closed")).unwrap();
        assert!(!plan(&s).unwrap().gates.kakariko);
    }

    #[test]
    fn only_an_open_forest_moves_the_opening_quest_step() {
        let mut s: Settings = Settings::default();
        assert_eq!(plan(&s).unwrap().opening_step(), None);
        s.set("open_forest", Value::s("open")).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.opening_step(), Some("Step03"));
        assert!(p.notes.iter().any(|n| n.contains("Meet_DekuTree Step03")));
    }

    #[test]
    fn starting_sword_shield_and_slingshot_are_accepted() {
        let mut s: Settings = Settings::default();
        s.set("starting_items", Value::set(&["slingshot", "kokiri_sword", "deku_shield"])).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.start.gear, vec!["Slingshot", "Kokiri Sword", "Deku Shield"]);
        assert_eq!(p.start.pouch, vec!["Weapon_Range_SlingShot", "Weapon_Sword_Kokiri", "Weapon_Shield_Deku"]);
        s.set("starting_items", Value::set(&["ocarina"])).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.start.gear.is_empty() && p.kit.logic() == vec![("Ocarina", 1)]);
        s.set("starting_items", Value::set(&["zeldas_letter"])).unwrap();
        assert!(plan(&s).err().unwrap().to_string().contains("zeldas_letter"));
    }

    #[test]
    fn a_bullet_bag_start_tier_brings_the_slingshot_once() {
        let mut s: Settings = Settings::default();
        for ids in [vec!["big_bullet_bag"], vec!["biggest_bullet_bag"], vec!["big_bullet_bag", "slingshot"], vec!["slingshot", "biggest_bullet_bag", "big_bullet_bag"]] {
            s.set("starting_items", Value::set(&ids)).unwrap();
            let p: Plan = plan(&s).unwrap();
            assert_eq!(p.start.gear, vec!["Slingshot"], "{ids:?}");
            assert_eq!(p.start.pouch, vec!["Weapon_Range_SlingShot"], "{ids:?}");
        }
        s.set("starting_items", Value::set(&["big_quiver", "big_bomb_bag", "bomb_bag"])).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.start.gear.is_empty() && p.start.pouch.is_empty());
    }

    #[test]
    fn starting_hearts_and_songs_are_applied_and_only_noted_at_their_defaults() {
        let d: Plan = plan(&Settings::default()).unwrap();
        assert!(d.notes[0].contains("starting_hearts=3") && d.notes[0].contains("starting_songs=[]"));
        assert_eq!(d.kit, crate::start_items::Kit::default());
        let mut s: Settings = Settings::default();
        s.set("starting_hearts", Value::Int(6)).unwrap();
        s.set("starting_songs", Value::set(&["sarias_song"])).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(!p.notes[0].contains("starting_hearts") && !p.notes[0].contains("starting_songs"));
        assert_eq!(p.kit.hearts, Some(6));
        assert_eq!(p.kit.logic(), vec![("Sarias Song", 1)]);
    }

    #[test]
    fn excluded_locations_pass_through() {
        let mut s: Settings = Settings::default();
        s.set("disabled_locations", Value::set(&["ZD Chest"])).unwrap();
        assert_eq!(plan(&s).unwrap().excluded, vec!["ZD Chest".to_string()]);
    }

    const ROAMING: [(&str, &str, &[&str]); 4] = [
        ("shuffle_smallkeys", "Small Keys", &["any_dungeon", "keysanity"]),
        ("shuffle_bosskeys", "Boss Keys", &["regional", "overworld", "any_dungeon", "keysanity"]),
        ("shuffle_ganon_bosskey", "Ganon's Boss Key", &["regional", "overworld", "any_dungeon", "keysanity"]),
        ("shuffle_mapcompass", "Maps and Compasses", &["regional", "any_dungeon", "keysanity"]),
    ];

    #[test]
    fn roaming_dungeon_items_need_the_dungeon_chests_shuffled() {
        for (id, label, values) in ROAMING {
            for v in values {
                for chests in ["off", "overworld", "dungeons", "all"] {
                    let mut s: Settings = Settings::default();
                    s.set(id, Value::s(v)).unwrap();
                    s.set("shuffle_chests", Value::s(chests)).unwrap();
                    let conflict: bool = match chests {
                        "off" | "overworld" => true,
                        "dungeons" => *v == "overworld",
                        _ => false,
                    };
                    let r: Res<Plan> = plan(&s);
                    assert_eq!(r.is_err(), conflict, "{id}={v} chests={chests}");
                    if conflict {
                        let e: String = r.err().unwrap().to_string();
                        assert!(e.contains(&format!("{id} is {v} while shuffle_chests is {chests}")), "{e}");
                        assert!(e.contains(&format!("set {label} to ")) && e.contains("Set Chests to "), "{e}");
                        assert!(!e.contains(';') && !e.contains('\u{2014}'), "{e}");
                    }
                }
            }
        }
    }

    #[test]
    fn small_keys_that_roam_over_unshuffled_chests_name_the_unsatisfiable_counts() {
        let mut s: Settings = Settings::default();
        s.set("shuffle_smallkeys", Value::s("keysanity")).unwrap();
        s.set("shuffle_chests", Value::s("overworld")).unwrap();
        let e: String = plan(&s).err().unwrap().to_string();
        assert!(e.contains("the small key chests stay as they are while the logic counts every key as roaming"), "{e}");
        s.set("shuffle_smallkeys", Value::s("dungeon")).unwrap();
        s.set("shuffle_bosskeys", Value::s("keysanity")).unwrap();
        let e: String = plan(&s).err().unwrap().to_string();
        assert!(e.contains("nothing of this kind can roam") && !e.contains("small key chests"), "{e}");
    }

    #[test]
    fn every_conflicting_class_is_listed_on_its_own_line() {
        let mut s: Settings = Settings::default();
        s.set("shuffle_chests", Value::s("off")).unwrap();
        for (id, _, values) in ROAMING {
            s.set(id, Value::s(values[values.len() - 1])).unwrap();
        }
        let e: String = plan(&s).err().unwrap().to_string();
        assert_eq!(e.lines().filter(|l| l.contains("while shuffle_chests is off")).count(), 4, "{e}");
    }

    #[test]
    fn items_that_do_not_roam_never_conflict_with_any_chest_mode() {
        for chests in ["off", "overworld", "dungeons", "all"] {
            for (id, _, _) in ROAMING {
                for v in ["vanilla", "dungeon"] {
                    let mut s: Settings = Settings::default();
                    s.set(id, Value::s(v)).unwrap();
                    s.set("shuffle_chests", Value::s(chests)).unwrap();
                    assert!(plan(&s).is_ok(), "{id}={v} chests={chests}");
                }
            }
            let mut s: Settings = Settings::default();
            for (id, v) in [("shuffle_bosskeys", "remove"), ("shuffle_ganon_bosskey", "remove"), ("shuffle_mapcompass", "startwith")] {
                s.set(id, Value::s(v)).unwrap();
            }
            s.set("shuffle_chests", Value::s(chests)).unwrap();
            assert!(plan(&s).is_ok(), "removed items chests={chests}");
        }
    }

    #[test]
    fn no_builtin_preset_trips_the_chest_guard_and_the_default_and_keysanity_still_plan() {
        assert!(plan(&Settings::default()).is_ok());
        for pr in crate::settings::presets::builtin().unwrap() {
            let s: Settings = pr.apply(&Settings::default()).unwrap();
            match plan(&s) {
                Ok(_) => {}
                Err(e) => assert!(!e.to_string().contains("while shuffle_chests"), "{}: {e}", pr.id),
            }
            if pr.id == "keysanity" {
                assert!(plan(&s).is_ok());
            }
        }
    }

    #[test]
    fn every_builtin_preset_generates_a_seed() {
        let mut bad: Vec<String> = Vec::new();
        for pr in crate::settings::presets::builtin().unwrap() {
            let s: Settings = pr.apply(&Settings::default()).unwrap();
            if let Err(e) = crate::slice::generate::generate(&s, "preset check") {
                bad.push(format!("{}: {e}", pr.id));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    fn aged(age: &str, door: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::start_age::SETTING, Value::s(age)).unwrap();
        s.set(crate::door_gate::SETTING, Value::s(door)).unwrap();
        s
    }

    const AGE_KEYS: [&str; 2] = ["starting_age", "skip_reward_from_rauru"];

    #[test]
    fn default_settings_plan_a_child_start_with_no_age_logic_or_note() {
        let p: Plan = plan(&Settings::default()).unwrap();
        assert_eq!(p.age, crate::start_age::Age::Child);
        let l: Vec<(&str, &str)> = p.logic();
        assert!(!l.iter().any(|(k, _)| AGE_KEYS.contains(k)), "{l:?}");
        assert!(!p.notes.iter().any(|n| n == crate::start_age::NOTE));
    }

    #[test]
    fn an_adult_start_with_an_open_door_plans_adult_logic_with_a_closed_or_open_forest() {
        for forest in ["closed", "open"] {
            let mut s: Settings = aged("adult", crate::door_gate::OPEN);
            s.set("open_forest", Value::s(forest)).unwrap();
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{forest}: {e}"));
            assert_eq!(p.age, crate::start_age::Age::Adult, "{forest}");
            let l: Vec<(&str, &str)> = p.logic();
            assert!(l.contains(&("starting_age", "adult")), "{forest}: {l:?}");
            assert!(l.contains(&("skip_reward_from_rauru", "free")), "{forest}: {l:?}");
            assert!(l.contains(&("open_door_of_time", "open")), "{forest}: {l:?}");
            assert!(p.notes.iter().any(|n| n == crate::start_age::NOTE), "{forest}");
        }
    }

    #[test]
    fn an_adult_or_random_start_behind_a_closed_door_is_planned() {
        for age in ["adult", "random"] {
            for door in [crate::door_gate::VANILLA, crate::door_gate::STONES, crate::door_gate::SONG_ONLY] {
                let p: Plan = plan(&aged(age, door)).unwrap_or_else(|e| panic!("{age} {door}: {e}"));
                let want: bool = door == crate::door_gate::SONG_ONLY || age == "adult";
                assert_eq!(p.door.only, want, "{age} {door}: {:?}", p.door);
            }
        }
    }

    fn sung(age: &str, door: &str, song: bool) -> Settings {
        let mut s: Settings = aged(age, door);
        s.set(crate::door_gate::SONG, Value::Bool(song)).unwrap();
        s
    }

    #[test]
    fn an_adult_start_behind_a_vanilla_or_classic_door_needs_only_the_song_of_time() {
        for door in [crate::door_gate::VANILLA, crate::door_gate::STONES] {
            for song in [true, false] {
                let p: Plan = plan(&sung("adult", door, song)).unwrap_or_else(|e| panic!("{door} {song}: {e}"));
                assert!(p.door.only, "{door} {song}: {:?}", p.door);
                let l: Vec<(&str, &str)> = p.logic();
                assert!(l.contains(&("open_door_of_time", "sot")), "{door} {song}: {l:?}");
                assert!(l.contains(&("starting_age", "adult")), "{door} {song}: {l:?}");
                assert!(l.contains(&("skip_reward_from_rauru", "free")), "{door} {song}: {l:?}");
                assert!(!l.contains(&("door_of_time_escape", "moat")), "{door} {song}: {l:?}");
                assert!(!p.start_flags().iter().any(|(k, _)| k == DOOR_OPENED), "{door} {song}: {:?}", p.start_flags());
                assert!(p.notes.iter().any(|n| n == crate::start_age::DOOR_NOTE), "{door} {song}");
                assert!(p.notes.iter().any(|n| n == crate::door_gate::SONG_ONLY_NOTE), "{door} {song}");
            }
        }
    }

    #[test]
    fn an_adult_classic_door_keeps_the_stones_for_zeldas_escape_and_vanilla_keeps_the_dungeons() {
        for song in [true, false] {
            let st: Vec<(&str, &str)> = plan(&sung("adult", crate::door_gate::STONES, song)).unwrap().logic();
            assert!(st.contains(&("door_of_time_condition", "stones")), "{song}: {st:?}");
            let va: Vec<(&str, &str)> = plan(&sung("adult", crate::door_gate::VANILLA, song)).unwrap().logic();
            assert!(!va.contains(&("door_of_time_condition", "stones")), "{song}: {va:?}");
        }
    }

    #[test]
    fn an_adult_song_only_door_plans_the_same_door_as_a_child_with_no_door_note() {
        let a: Plan = plan(&aged("adult", crate::door_gate::SONG_ONLY)).unwrap();
        let c: Plan = plan(&aged("child", crate::door_gate::SONG_ONLY)).unwrap();
        assert_eq!(a.door, c.door);
        assert!(!a.notes.iter().any(|n| n == crate::start_age::DOOR_NOTE));
    }

    #[test]
    fn a_random_start_plans_the_same_door_as_a_child_for_every_door_choice() {
        for door in [crate::door_gate::VANILLA, crate::door_gate::STONES, crate::door_gate::SONG_ONLY, crate::door_gate::OPEN] {
            for song in [true, false] {
                let r: Plan = plan(&sung("random", door, song)).unwrap_or_else(|e| panic!("{door} {song}: {e}"));
                let c: Plan = plan(&sung("child", door, song)).unwrap();
                assert_eq!(r.door, c.door, "{door} {song}");
            }
        }
    }

    #[test]
    fn a_child_start_plans_every_door_choice_as_before() {
        use crate::door_gate::{Need, Opts};
        let base: [(&str, &str); 7] = [("spirit_key_layout", "shuffled"), FIRE_LOOP, WATER_NORTH, FOREST_FIRST, (crate::bombchu_bag::SETTING, "off"), (crate::open_world::EPONA, "1"), crate::open_world::trade::LOGIC[0]];
        let flags: Vec<(String, bool)> = vec![(FIRE_LOOP_FLAG.to_string(), true), (WATER_NORTH_FLAG.to_string(), true), (FOREST_FIRST_FLAG.to_string(), true)];
        let rows: [(&str, Opts, Vec<(&str, &str)>, Vec<(String, bool)>, usize, Vec<&str>); 4] = [
            (
                crate::door_gate::VANILLA,
                Opts { need: Need::Vanilla, song: true, only: false, open: false, moat: false },
                base.to_vec(),
                flags.clone(),
                36,
                vec![crate::door_gate::ALTAR_NOTE, crate::door_gate::VANILLA_NOTE, crate::door_gate::ESCAPE_DUNGEONS_NOTE],
            ),
            (
                crate::door_gate::STONES,
                Opts { need: Need::Stones, song: true, only: false, open: false, moat: false },
                [&base[..], &[("door_of_time_condition", "stones")]].concat(),
                flags.clone(),
                36,
                vec![crate::door_gate::ALTAR_NOTE, crate::door_gate::NOTE, crate::door_gate::ESCAPE_NOTE],
            ),
            (
                crate::door_gate::SONG_ONLY,
                Opts { need: Need::Vanilla, song: true, only: true, open: false, moat: true },
                [&base[..], &[("door_of_time_escape", "moat"), ("open_door_of_time", "sot")]].concat(),
                flags.clone(),
                36,
                vec![crate::door_gate::MOAT_NOTE, crate::door_gate::ALTAR_NOTE, crate::door_gate::SONG_ONLY_NOTE],
            ),
            (
                crate::door_gate::OPEN,
                Opts { need: Need::Vanilla, song: true, only: false, open: true, moat: true },
                [&[("open_door_of_time", "open")][..], &base[..], &[("door_of_time_escape", "moat")]].concat(),
                [&[(DOOR_OPENED.to_string(), true)][..], &flags[..]].concat(),
                35,
                vec![crate::door_gate::MOAT_NOTE],
            ),
        ];
        let mine: [&str; 10] = [
            crate::door_gate::ALTAR_NOTE,
            crate::door_gate::VANILLA_NOTE,
            crate::door_gate::NOTE,
            crate::door_gate::ESCAPE_NOTE,
            crate::door_gate::ESCAPE_DUNGEONS_NOTE,
            crate::door_gate::SONG_ONLY_NOTE,
            crate::door_gate::MOAT_NOTE,
            crate::door_gate::SONGLESS_NOTE,
            crate::start_age::DOOR_NOTE,
            crate::start_age::NOTE,
        ];
        for (door, o, l, f, n, dn) in rows {
            // The rows are the moat escape (Zelda's Escape defaults to Vanilla since 17a773f); it
            // only applies to the Song Only and Open doors.
            let mut s: Settings = aged("child", door);
            s.set(crate::door_gate::ESCAPE, Value::s(crate::door_gate::MOAT_CHOICE)).unwrap();
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{door}: {e}"));
            assert_eq!(p.door, o, "{door}");
            assert_eq!(p.logic(), l, "{door}");
            assert_eq!(p.start_flags(), f, "{door}");
            assert_eq!(p.notes.len(), n, "{door}: {:?}", p.notes);
            let got: Vec<&str> = p.notes.iter().map(|x| x.as_str()).filter(|x| mine.contains(x)).collect();
            assert_eq!(got, dn, "{door}");
        }
    }

    #[test]
    fn an_adult_start_with_a_closed_condition_and_the_old_open_door_toggle_is_accepted() {
        let mut s: Settings = aged("adult", crate::door_gate::VANILLA);
        s.set("open_door_of_time", Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.age, crate::start_age::Age::Adult);
        assert!(p.logic().contains(&("starting_age", "adult")));
    }

    #[test]
    fn a_random_start_with_an_open_door_plans_with_no_age_override() {
        let p: Plan = plan(&aged("random", crate::door_gate::OPEN)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.age, crate::start_age::Age::Unsettled);
        let l: Vec<(&str, &str)> = p.logic();
        assert!(!l.iter().any(|(k, _)| AGE_KEYS.contains(k)), "{l:?}");
    }

    fn adult_roll(s: &Settings) -> Settings {
        (0..64).map(|i| crate::start_age::settle(s, &format!("roll {i}")).unwrap()).find(|x| x.text(crate::start_age::SETTING).unwrap() == "adult").unwrap()
    }

    fn named(p: &Plan, name: &str) -> Vec<(&'static str, u32)> {
        p.kit.logic().into_iter().filter(|(x, _)| *x == name).collect()
    }

    #[test]
    fn an_adult_behind_a_closed_door_with_default_shuffles_starts_with_the_song_of_time_and_an_ocarina() {
        let cases: [(&str, Settings); 3] = [
            ("song", aged("adult", crate::door_gate::SONG_ONLY)),
            ("random vanilla", adult_roll(&aged("random", crate::door_gate::VANILLA))),
            ("stones", aged("adult", crate::door_gate::STONES)),
        ];
        for (tag, s) in cases {
            assert_eq!(s.text(crate::start_age::SETTING).unwrap(), "adult", "{tag}");
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert_eq!(named(&p, "Song of Time"), vec![("Song of Time", 1)], "{tag}: {:?}", p.kit.logic());
            assert_eq!(named(&p, "Ocarina"), vec![("Ocarina", 1)], "{tag}: {:?}", p.kit.logic());
            assert!(p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE), "{tag}");
            assert!(p.notes.iter().any(|n| n == crate::start_age::OCARINA_NOTE), "{tag}");
        }
    }

    #[test]
    fn an_adult_behind_a_closed_door_with_songs_anywhere_starts_with_the_ocarina_only() {
        for door in [crate::door_gate::SONG_ONLY, crate::door_gate::STONES, crate::door_gate::VANILLA] {
            let mut s: Settings = aged("adult", door);
            s.set("shuffle_songs", Value::s("anywhere")).unwrap();
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{door}: {e}"));
            assert!(!p.ocarinas || !p.rewards.on, "{door}");
            assert_eq!(named(&p, "Ocarina"), vec![("Ocarina", 1)], "{door}: {:?}", p.kit.logic());
            assert!(named(&p, "Song of Time").is_empty(), "{door}: {:?}", p.kit.logic());
            assert!(!p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE), "{door}");
        }
    }

    #[test]
    fn an_adult_behind_a_closed_door_with_songs_in_their_own_spots_does_not_start_with_the_song_of_time() {
        for door in [crate::door_gate::SONG_ONLY, crate::door_gate::STONES, crate::door_gate::VANILLA] {
            let mut s: Settings = aged("adult", door);
            s.set("shuffle_songs", Value::s("own")).unwrap();
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{door}: {e}"));
            assert!(named(&p, "Song of Time").is_empty(), "{door}: {:?}", p.kit.logic());
            assert!(!p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE), "{door}");
        }
    }

    #[test]
    fn an_adult_behind_a_closed_door_with_ocarinas_shuffled_does_not_start_with_an_ocarina() {
        let mut s: Settings = aged("adult", crate::door_gate::STONES);
        s.set(crate::slice::pick::OCARINAS, Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap();
        assert!(p.ocarinas && p.rewards.on);
        assert!(named(&p, "Ocarina").is_empty(), "{:?}", p.kit.logic());
        assert_eq!(named(&p, "Song of Time"), vec![("Song of Time", 1)], "{:?}", p.kit.logic());
        assert!(!p.notes.iter().any(|n| n == crate::start_age::OCARINA_NOTE));
        assert!(p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE));
    }

    #[test]
    fn an_adult_behind_an_open_door_gets_no_door_items() {
        let p: Plan = plan(&aged("adult", crate::door_gate::OPEN)).unwrap();
        assert_eq!(p.kit, crate::start_items::Kit::default());
        assert!(!p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE || n == crate::start_age::OCARINA_NOTE));
    }

    #[test]
    fn a_child_start_keeps_its_kit_notes_and_pool_for_the_same_settings() {
        let mut cases: Vec<(String, Settings, usize, bool)> = Vec::new();
        for (door, n) in [(crate::door_gate::SONG_ONLY, 36), (crate::door_gate::VANILLA, 36), (crate::door_gate::STONES, 36), (crate::door_gate::OPEN, 35)] {
            for (songs, extra) in [("off", 0), ("anywhere", 1), ("own", 1)] {
                let mut s: Settings = aged("child", door);
                s.set("shuffle_songs", Value::s(songs)).unwrap();
                cases.push((format!("{door} {songs}"), s, n + extra, true));
            }
        }
        let mut oc: Settings = aged("child", crate::door_gate::STONES);
        oc.set(crate::slice::pick::OCARINAS, Value::Bool(true)).unwrap();
        cases.push(("stones ocarinas".to_string(), oc, 36, true));
        for (tag, s, n, active) in cases {
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert_eq!(p.kit, crate::start_items::Kit::default(), "{tag}");
            assert_eq!(p.notes.len(), n, "{tag}: {:?}", p.notes);
            assert!(!p.notes.iter().any(|x| x == crate::start_age::SONG_NOTE || x == crate::start_age::OCARINA_NOTE), "{tag}");
            assert_eq!(crate::start_items::pool::active(&p), active, "{tag}");
        }
    }

    fn forested(age: &str, forest: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::start_age::SETTING, Value::s(age)).unwrap();
        s.set("open_forest", Value::s(forest)).unwrap();
        s.set(crate::difficulty::GATES, Value::Bool(true)).unwrap();
        s
    }

    fn forest_notes(p: &Plan) -> usize {
        p.notes.iter().filter(|n| *n == crate::start_age::FOREST_NOTE).count()
    }

    #[test]
    fn an_adult_start_with_a_closed_forest_plans_like_an_open_forest() {
        let c: Plan = plan(&forested("adult", "closed")).unwrap();
        let o: Plan = plan(&forested("adult", "open")).unwrap();
        assert!(!o.difficulty.gate_list().is_empty());
        assert_eq!(c.gates.forest, o.gates.forest);
        assert_eq!(c.logic(), o.logic());
        assert_eq!(c.start_flags(), o.start_flags());
        assert_eq!(c.defaults(), o.defaults());
        assert_eq!(c.opening_step(), o.opening_step());
        assert_eq!(c.difficulty.gate_list(), o.difficulty.gate_list());
        assert_eq!(forest_notes(&c), 1, "{:?}", c.notes);
        assert_eq!(c.notes, o.notes);
    }

    #[test]
    fn an_adult_start_with_an_open_forest_has_the_forest_note_once() {
        let p: Plan = plan(&forested("adult", "open")).unwrap();
        assert_eq!(forest_notes(&p), 1, "{:?}", p.notes);
    }

    #[test]
    fn old_adult_strings_with_either_forest_plan_the_forest_note_once() {
        for t in ["OOTRR1-AIAQCJQBAETQCAJTAEAU4AICNEAQBBYBAEACMTI", "OOTRR1-AIAQCAYBAATACAJHAEATGAIBJYAQE2IBACDQCAIAQMIQ"] {
            let s: Settings = Settings::decode(t).unwrap().settings;
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert_eq!(forest_notes(&p), 1, "{t}: {:?}", p.notes);
        }
    }

    #[test]
    fn a_child_start_with_either_forest_has_no_forest_note() {
        for f in ["closed", "open"] {
            let mut s: Settings = Settings::default();
            s.set("open_forest", Value::s(f)).unwrap();
            let p: Plan = plan(&s.finish().unwrap()).unwrap_or_else(|e| panic!("{f}: {e}"));
            assert_eq!(p.age, crate::start_age::Age::Child, "{f}");
            assert_eq!(forest_notes(&p), 0, "{f}: {:?}", p.notes);
        }
    }

    #[test]
    fn a_child_start_with_a_closed_forest_keeps_it_closed_and_refuses_the_zelda_skip() {
        let s: Settings = forested("child", "closed");
        let p: Plan = plan(&s).unwrap();
        assert_eq!(p.gates.forest, Forest::Closed);
        assert_eq!(forest_notes(&p), 0, "{:?}", p.notes);
        let mut z: Settings = s.clone();
        z.set(crate::open_world::zelda::SKIP, Value::Bool(true)).unwrap();
        let e: String = plan(&z).err().unwrap().to_string();
        assert!(e.contains("skip_child_zelda is on while open_forest is closed"), "{e}");
    }

    #[test]
    fn an_adult_start_with_a_closed_forest_accepts_the_zelda_skip() {
        let mut s: Settings = forested("adult", "closed");
        s.set(crate::open_world::zelda::SKIP, Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        assert!(p.gates.zelda);
    }

    #[test]
    fn only_an_adult_plan_gives_rauru_check_at_new_game() {
        let a: Plan = plan(&aged("adult", crate::door_gate::OPEN)).unwrap_or_else(|e| panic!("{e}"));
        assert!(crate::slice::edit::skipped_locations(&a).contains(&crate::story_skip::RAURU_LOC));
        let c: Plan = plan(&Settings::default()).unwrap();
        assert!(!crate::slice::edit::skipped_locations(&c).contains(&crate::story_skip::RAURU_LOC));
        let o: Plan = plan(&aged("child", crate::door_gate::OPEN)).unwrap();
        assert!(!crate::slice::edit::skipped_locations(&o).contains(&crate::story_skip::RAURU_LOC));
    }

    fn rewarded(age: &str, door: &str, rewards: &str) -> Settings {
        let mut s: Settings = aged(age, door);
        s.set(DUNGEON_REWARDS, Value::s(rewards)).unwrap();
        s
    }

    const DOOR_NOTES: [&str; 10] = [
        crate::door_gate::ALTAR_NOTE,
        crate::door_gate::VANILLA_NOTE,
        crate::door_gate::NOTE,
        crate::door_gate::ESCAPE_NOTE,
        crate::door_gate::ESCAPE_DUNGEONS_NOTE,
        crate::door_gate::SONG_ONLY_NOTE,
        crate::door_gate::MOAT_NOTE,
        crate::door_gate::SONGLESS_NOTE,
        crate::start_age::DOOR_NOTE,
        crate::start_age::NOTE,
    ];

    fn door_notes(p: &Plan) -> Vec<String> {
        p.notes.iter().filter(|n| DOOR_NOTES.contains(&n.as_str())).cloned().collect()
    }

    fn keeps_classic(p: &Plan, tag: &str) {
        use crate::door_gate::{Need, Opts};
        assert_eq!(p.age, crate::start_age::Age::Adult, "{tag}");
        assert_eq!(p.door, Opts { need: Need::Stones, song: true, only: false, open: false, moat: false }, "{tag}");
        let l: Vec<(&str, &str)> = p.logic();
        assert!(l.contains(&("door_of_time_condition", "stones")), "{tag}: {l:?}");
        assert!(!l.contains(&("open_door_of_time", "sot")), "{tag}: {l:?}");
        assert!(l.contains(&("starting_age", "adult")), "{tag}: {l:?}");
        assert!(p.notes.iter().any(|n| n == crate::door_gate::NOTE), "{tag}: {:?}", p.notes);
        assert!(!p.notes.iter().any(|n| n == crate::start_age::DOOR_NOTE), "{tag}: {:?}", p.notes);
        assert!(!p.notes.iter().any(|n| n == crate::door_gate::SONG_ONLY_NOTE), "{tag}: {:?}", p.notes);
        assert_eq!(named(p, "Song of Time"), vec![("Song of Time", 1)], "{tag}: {:?}", p.kit.logic());
        assert_eq!(named(p, "Ocarina"), vec![("Ocarina", 1)], "{tag}: {:?}", p.kit.logic());
        assert!(p.notes.iter().any(|n| n == crate::start_age::SONG_NOTE), "{tag}");
        assert!(p.notes.iter().any(|n| n == crate::start_age::OCARINA_NOTE), "{tag}");
    }

    #[test]
    fn an_adult_start_behind_a_classic_door_with_the_stones_anywhere_keeps_the_classic_door() {
        let p: Plan = plan(&rewarded("adult", crate::door_gate::STONES, "anywhere")).unwrap_or_else(|e| panic!("{e}"));
        assert!(p.rewards.dungeon_rewards);
        keeps_classic(&p, "anywhere");
    }

    #[test]
    fn an_adult_start_behind_a_classic_door_with_the_stones_at_the_end_of_dungeons_keeps_the_classic_door() {
        let p: Plan = plan(&rewarded("adult", crate::door_gate::STONES, "dungeons")).unwrap_or_else(|e| panic!("{e}"));
        assert!(p.rewards.dungeon_rewards);
        keeps_classic(&p, "dungeons");
    }

    #[test]
    fn an_adult_classic_door_with_shuffled_stones_still_needs_the_song_when_the_song_is_not_required() {
        for rewards in ["anywhere", "dungeons"] {
            let mut s: Settings = rewarded("adult", crate::door_gate::STONES, rewards);
            s.set(crate::door_gate::SONG, Value::Bool(false)).unwrap();
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{rewards}: {e}"));
            keeps_classic(&p, rewards);
            assert!(!p.notes.iter().any(|n| n == crate::door_gate::SONGLESS_NOTE), "{rewards}: {:?}", p.notes);
        }
    }

    #[test]
    fn an_adult_classic_door_with_the_stones_at_their_bosses_or_rewards_off_stays_song_only() {
        let mut off: Settings = rewarded("adult", crate::door_gate::STONES, "anywhere");
        off.set("shuffle_rewards", Value::s("off")).unwrap();
        for (tag, s) in [("rewards vanilla", rewarded("adult", crate::door_gate::STONES, "vanilla")), ("rewards off", off)] {
            let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{tag}: {e}"));
            assert!(p.door.only, "{tag}: {:?}", p.door);
            assert!(p.door.song, "{tag}: {:?}", p.door);
            assert!(p.logic().contains(&("open_door_of_time", "sot")), "{tag}: {:?}", p.logic());
            assert!(p.notes.iter().any(|n| n == crate::start_age::DOOR_NOTE), "{tag}: {:?}", p.notes);
        }
    }

    #[test]
    fn an_adult_vanilla_song_only_or_open_door_plans_the_same_door_whatever_the_dungeon_rewards() {
        for door in [crate::door_gate::VANILLA, crate::door_gate::SONG_ONLY, crate::door_gate::OPEN] {
            for song in [true, false] {
                let mut base: Settings = rewarded("adult", door, "vanilla");
                base.set(crate::door_gate::SONG, Value::Bool(song)).unwrap();
                let want: Plan = plan(&base).unwrap_or_else(|e| panic!("{door} {song}: {e}"));
                for rewards in ["anywhere", "dungeons"] {
                    let mut s: Settings = rewarded("adult", door, rewards);
                    s.set(crate::door_gate::SONG, Value::Bool(song)).unwrap();
                    let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{door} {song} {rewards}: {e}"));
                    assert_eq!(p.door, want.door, "{door} {song} {rewards}");
                    assert_eq!(door_notes(&p), door_notes(&want), "{door} {song} {rewards}");
                    assert_eq!(p.door.logic(), want.door.logic(), "{door} {song} {rewards}");
                }
            }
        }
    }

    #[test]
    fn a_child_start_plans_the_same_door_for_every_door_and_dungeon_rewards_choice() {
        for door in [crate::door_gate::VANILLA, crate::door_gate::STONES, crate::door_gate::SONG_ONLY, crate::door_gate::OPEN] {
            for song in [true, false] {
                let mut base: Settings = rewarded("child", door, "vanilla");
                base.set(crate::door_gate::SONG, Value::Bool(song)).unwrap();
                let want: Plan = plan(&base).unwrap_or_else(|e| panic!("{door} {song}: {e}"));
                let mut bad: Vec<String> = Vec::new();
                let read: crate::door_gate::Opts = crate::door_gate::read(&base, want.gates.door, &mut bad);
                assert_eq!(want.door, read, "{door} {song}");
                assert!(!want.notes.iter().any(|n| n == crate::start_age::DOOR_NOTE), "{door} {song}");
                for rewards in ["anywhere", "dungeons"] {
                    let mut s: Settings = rewarded("child", door, rewards);
                    s.set(crate::door_gate::SONG, Value::Bool(song)).unwrap();
                    let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{door} {song} {rewards}: {e}"));
                    assert_eq!(p.door, want.door, "{door} {song} {rewards}");
                    assert_eq!(door_notes(&p), door_notes(&want), "{door} {song} {rewards}");
                    assert_eq!(p.kit, want.kit, "{door} {song} {rewards}");
                }
            }
        }
    }

    #[test]
    fn a_random_start_that_rolls_adult_behind_a_classic_door_with_the_stones_anywhere_keeps_the_classic_door() {
        let s: Settings = adult_roll(&rewarded("random", crate::door_gate::STONES, "anywhere"));
        assert_eq!(s.text(crate::start_age::SETTING).unwrap(), "adult");
        let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        keeps_classic(&p, "random adult");
    }

    fn sworded(age: &str, on: bool) -> Settings {
        let mut s: Settings = aged(age, crate::door_gate::OPEN);
        s.set(crate::master_sword::SETTING, Value::Bool(on)).unwrap();
        s
    }

    fn count(p: &Plan, note: &str) -> usize {
        p.notes.iter().filter(|n| *n == note).count()
    }

    #[test]
    fn the_no_sword_note_reads_as_planned() {
        assert_eq!(
            crate::start_age::NO_SWORD_NOTE,
            "You start as an adult in the Temple of Time. The Master Sword is shuffled, so you have no sword until you find it. Rauru's reward is given when a new game starts."
        );
    }

    #[test]
    fn an_adult_start_with_master_sword_shuffle_notes_no_sword_once_and_not_the_sword_note() {
        let p: Plan = plan(&sworded("adult", true)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(p.age, crate::start_age::Age::Adult);
        assert_eq!(count(&p, crate::start_age::NO_SWORD_NOTE), 1, "{:?}", p.notes);
        assert_eq!(count(&p, crate::start_age::NOTE), 0, "{:?}", p.notes);
    }

    #[test]
    fn an_adult_start_without_master_sword_shuffle_keeps_the_sword_note() {
        let p: Plan = plan(&sworded("adult", false)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(count(&p, crate::start_age::NOTE), 1, "{:?}", p.notes);
        assert_eq!(count(&p, crate::start_age::NO_SWORD_NOTE), 0, "{:?}", p.notes);
    }

    #[test]
    fn a_random_start_rolled_adult_with_master_sword_shuffle_notes_no_sword() {
        let s: Settings = adult_roll(&sworded("random", true));
        assert_eq!(s.text(crate::start_age::SETTING).unwrap(), "adult");
        assert!(s.flag(crate::master_sword::SETTING).unwrap());
        let p: Plan = plan(&s).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(count(&p, crate::start_age::NO_SWORD_NOTE), 1, "{:?}", p.notes);
        assert_eq!(count(&p, crate::start_age::NOTE), 0, "{:?}", p.notes);
    }

    #[test]
    fn a_child_start_has_neither_adult_sword_note_with_the_shuffle_on_or_off() {
        for on in [true, false] {
            let p: Plan = plan(&sworded("child", on)).unwrap_or_else(|e| panic!("{on}: {e}"));
            assert_eq!(count(&p, crate::start_age::NO_SWORD_NOTE), 0, "{on}: {:?}", p.notes);
            assert_eq!(count(&p, crate::start_age::NOTE), 0, "{on}: {:?}", p.notes);
        }
    }

    #[test]
    fn no_ammo_drops_emits_limited_ammo_in_logic() {
        let off: Plan = plan(&Settings::default()).unwrap();
        assert!(!off.logic().contains(&(crate::difficulty::drops::LIMITED_AMMO, "true")));
        let mut s: Settings = Settings::default();
        s.set(crate::difficulty::NO_AMMO, Value::Bool(true)).unwrap();
        let on: Plan = plan(&s).unwrap();
        assert!(on.logic().contains(&(crate::difficulty::drops::LIMITED_AMMO, "true")));
        assert!(!on.notes.iter().any(|n| n == crate::chu_drops::NOTE));
    }

    #[test]
    fn no_ammo_drops_with_bombchus_in_logic_omits_free_bombchu_drops_and_chu_drops_note() {
        let mut s: Settings = Settings::default();
        s.set(crate::difficulty::NO_AMMO, Value::Bool(true)).unwrap();
        s.set(crate::slice::bombchus::SETTING, Value::Bool(true)).unwrap();
        let p: Plan = plan(&s).unwrap();
        let l: Vec<(&str, &str)> = p.logic();
        assert!(l.contains(&(crate::difficulty::drops::LIMITED_AMMO, "true")));
        assert!(!l.contains(&(crate::slice::bombchus::LOGIC_KEY, "true")));
        assert!(!p.notes.iter().any(|n| n == crate::chu_drops::NOTE));
        assert!(!p.notes.iter().any(|n| n == crate::slice::bombchus::NOTE));
        assert!(p.notes.iter().any(|n| n == NO_AMMO_CHUS_NOTE));
        assert!(!NO_AMMO_CHUS_NOTE.contains(';') && !NO_AMMO_CHUS_NOTE.contains('\u{2014}'));
    }
}
