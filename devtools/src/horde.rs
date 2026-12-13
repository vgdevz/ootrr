use std::collections::BTreeMap;
use std::collections::HashMap as Map;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::custom_enemies::tektites::plain;
use ootrr_core::difficulty::extras::{fresh, gyaml, pos, raw, room, EXT, SKIP_DIR};
use ootrr_core::difficulty::ground::{self, Ground};
use ootrr_core::difficulty::moving_ground::{self as mg, Movers as Mv};
pub use ootrr_core::difficulty::horde::{map_of, wanted};
pub use ootrr_core::enemy_rando::plan::MAX_EXTRAS_PER_ROOM as ROOM_CAP;
use ootrr_core::error::Res;
use ootrr_core::qol::Have;
use ootrr_core::rng::Rng;
use ootrr_core::romfs::Romfs;

pub const SALT: &str = "horde";
pub const MAP_CAP: usize = 900;
pub const ACTIVE_CAP: usize = 350;
pub const ACTIVE_RADIUS: f32 = 60.0;
pub const CLUSTER_CAP: usize = 45;
pub const SPREAD_STAGES: [(f32, f32, usize); 3] = [(4.0, 2.5, 6), (2.2, 1.6, 12), (1.2, 1.0, 20)];
pub const SPREAD_GROUP_REACH: (f32, f32) = (2.5, 5.5);
pub const SPREAD_GROUP_MAX: u32 = 3;
pub const SPREAD_STAGE_RUN: usize = 60;
pub const SPREAD_PERCH_SHARE: u64 = 25;
pub const SPREAD_GUARD_SHARE: u64 = 20;
pub const GROUND_AREA: f32 = 4.0;
pub const AIR_AREA: f32 = 7.5;
pub const WATER_PER_ANCHOR: usize = 20;
pub const WATER_KEY: i64 = -1;
pub const OUTDOOR: i64 = 1 << 32;
pub const SAFE_CLEAR: f32 = 5.0;
pub const SAFE_WIDE: f32 = 10.0;
pub const SAFE_BAND: f32 = 12.0;
pub const SAFE_FEW: usize = 2;
pub const SAFE_ARC: f32 = 120.0;
pub const ARRIVAL_ANCHOR: &str = "DestinationAnchor";
pub const ARRIVAL_NAMES: &[&str] = &["FieldDungeonEntranceGo", "SwapRestartPosAnchor", "HidingHole_HoleExit", "HidingHole_HoleEntrance", "HidingHole_FieldExitGo", "HidingHole_FieldEntranceGo", "PlayerPos", "ReturnHome", "HidingHoleCoverDisappearStrom_SafePosition"];
pub const ARRIVALS: &[&str] = &["StartPos", "AbilityChangeAreaForSceneChange", "ChangeBancBeforehandAnchor", "Obj_WarpPoint_A_01", "FieldAndDungeonEntranceEventRequestActor", "MapIconEntranceAnchor"];
pub const CALM: &[&str] = &["Enemy_LikeLike", "Enemy_Dekubaba", "Enemy_Amos", "Enemy_TorchSlug", "Enemy_Skullwalltula", "Enemy_Floormaster"];
pub const CLUSTER_RADIUS: f32 = 15.0;
pub const NEW_KINDS_CAP: usize = 8;
pub const SPACING: f32 = 0.5;
pub const GROUP_SPACING: f32 = 0.5;
pub const GROUP_REACH: (f32, f32) = (1.6, 3.6);
pub const NEAR_HOME: (f32, f32) = (4.0, 14.0);
pub const WATER_REACH: (f32, f32) = (3.0, 15.0);
pub const RESHUFFLE_WATER_REACH: (f32, f32) = (0.0, 2.5);
pub const WATER_DRY: f32 = 3.0;
pub const RESHUFFLE_WATER_DRY: f32 = 0.8;
pub const WATER_SHORE_ROOFED: f32 = 4.5;
pub const WATER_SHORE_OPEN: f32 = 9.0;
pub const RESHUFFLE_WATER_SHORE_OPEN: f32 = 24.0;
pub const WATER_ROOF: f32 = 10.0;
pub const RESHUFFLE_VANILLA_WEIGHT: usize = 25;
pub const RESHUFFLE_BASE_WEIGHT: usize = 75;
pub const RESHUFFLE_BASE_SHARES: [usize; 3] = [55, 25, 20];
pub const TRIES: usize = 40;
pub const MAX_FACE: f32 = 20000.0;
pub const MIN_PATCH: f32 = 150.0;
pub const LIVED: f32 = 1.0;
pub const LIVED_MIN: u32 = 3;
pub const PROP_REACH: f32 = 30.0;
pub const SCENERY: &[&str] = &["Land_", "Tree_", "EftLoc", "SoundLocator", "Foliage", "Env", "Animal", "EnvironmentalAnimal"];
pub const PROP_BAND: f32 = 12.0;
pub const AREA_PER_FOE: f32 = 30.0;
pub const ROOM_REACH: f32 = 25.0;
pub const ROOM_BAND: f32 = 6.0;
pub const DUNGEON_LIFT: f32 = 2.5;
pub const GRAIN: u64 = 1 << 20;
pub const LOCAL_WEIGHT: u32 = 3;
pub const NEAR_SHARE: u64 = 60;
pub const SAND_MAPS: &[&str] = &["HountedWasteland_Child", "HountedWasteland_Adult", "DesertColossus_Child", "DesertColossus_Adult"];
pub const BIG: &[&str] = &["Enemy_LikeLike", "Enemy_Wolfos", "Enemy_Stalfos", "Enemy_Dinolfos", "Enemy_Dodongo", "Enemy_ReDead", "Enemy_IronKnuckle", "Enemy_Moblin", "Enemy_Floormaster", "Enemy_Amos", "Enemy_Gibdo", "Enemy_DeadHand", "Enemy_Lizalfos"];
pub const BIG_GAP: f32 = 8.0;
pub const KNIGHT_PREFIX: &str = "Enemy_IronKnuckle";
pub const KNIGHTS_FIELD: usize = 2;
pub const KNIGHTS_ELSEWHERE: usize = 1;
pub const PERCHERS: &[&str] = &["Enemy_Keese", "Enemy_Keese_Ice", "Enemy_Keese_Fire"];
pub const PERCH_TREE: &str = "Tree";
pub const PERCH_LIFT: f32 = 4.0;
pub const PERCH_WALL_LIFT: f32 = 3.0;
pub const PERCH_NUDGE: f32 = 0.8;
pub const HOME_ONLY: &[&str] = &["Enemy_Keese_Fire"];
pub const BLASTERS: &[&str] = &["Enemy_Dodongo", "Enemy_BabyDodongo"];
pub const NO_BLASTERS: &[&str] = &["DodongoCavern"];
pub const BLASTABLE: &[&str] = &["WallCrack", "CrackWall", "HitOnlyBomb", "HitBomb", "Obj_InsideTheDekuTree_SpiderWeb", "InteractiveSpiderWeb", "BreakableRock", "BombRock"];
pub const SIGHTS: &[&str] = &["Tree", "LookAttentionActor", "InterestSpotActor"];
pub const GUARD_SHARE: u64 = 50;
pub const GUARD_REACH: (f32, f32) = (4.0, 10.0);
pub const RISING_WATER: &[&str] = &["WaterTemple"];
pub const NO_MINIBOSS: &[&str] = &["KokiriForest_Child"];
pub const FIGHT_SKIP: &[&str] = &["Gold", "Scrub", "DungeonBoss", "_Dictionary", "Haribote", "Attention", "Manager", "Performer"];
pub const BOSSY: &[&str] = &["Enemy_DungeonBoss", "Enemy_MiddleBoss"];
pub const AVOID: &[(&str, f32)] = &[
    ("DestinationAnchor", 5.0),
    ("StartPos", 5.0),
    ("ChangeBancBeforehandAnchor", 5.0),
    ("AbilityChangeAreaForSceneChange", 5.0),
    ("FieldAndDungeonEntranceEventRequestActor", 5.0),
    ("MapIconEntranceAnchor", 5.0),
    ("EventRequestActor", 4.0),
    ("EventProxyRequestActor", 4.0),
    ("Npc_", 8.0),
    ("Shop_", 6.0),
    ("Obj_TBox", 2.5),
    ("SignBoard", 2.0),
    ("Signboard", 2.0),
    ("GossipStone", 3.0),
    ("Door", 3.0),
    ("Warp", 5.0),
    ("_Inside_", 5.0),
    ("_Interior_", 6.0),
    ("Fishing", 15.0),
    ("Horse", 10.0),
    ("Obj_FairySpirit", 5.0),
    ("Obj_EnemyCounter", 4.0),
    ("Enemy_DungeonBoss", 40.0),
    ("Enemy_MiddleBoss", 25.0),
    ("Enemy_Skulltula_Gold", 3.0),
    ("LonLon", 45.0),
    ("TempleOfTime", 30.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Flat,
    Gentle,
    Any,
    Fly,
    Water,
    Ceiling,
    Sand,
    Mini,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    pub gyaml: &'static str,
    pub class: Class,
    pub fun: u32,
    pub lift: f32,
    pub group: u32,
}

const fn k(gyaml: &'static str, class: Class, fun: u32, lift: f32, group: u32) -> Kind {
    Kind { gyaml, class, fun, lift, group }
}

pub const KINDS: &[Kind] = &[
    k("Enemy_Stalfos", Class::Mini, 3, 0.0, 1),
    k("Enemy_Dinolfos", Class::Mini, 3, 0.0, 2),
    k("Enemy_IronKnuckle_Silver", Class::Mini, 2, 0.0, 1),
    k("Enemy_Wolfos_White", Class::Mini, 2, 0.0, 1),
    k("Enemy_Wolfos", Class::Flat, 3, 0.0, 3),
    k("Enemy_Floormaster", Class::Flat, 2, 0.0, 1),
    k("Enemy_Dodongo", Class::Flat, 2, 0.0, 2),
    k("Enemy_Amos", Class::Flat, 1, 0.0, 2),
    k("Enemy_Peahat", Class::Flat, 2, 0.0, 1),
    k("Enemy_Freezard", Class::Flat, 2, 0.0, 2),
    k("Enemy_Spike", Class::Flat, 1, 0.0, 2),
    k("Enemy_LikeLike", Class::Gentle, 3, 0.0, 2),
    k("Enemy_ReDead", Class::Gentle, 1, 0.0, 3),
    k("Enemy_Gibdo", Class::Gentle, 2, 0.0, 2),
    k("Enemy_BabyDodongo", Class::Gentle, 2, 0.0, 4),
    k("Enemy_TorchSlug", Class::Gentle, 1, 0.0, 2),
    k("Enemy_Dekubaba", Class::Gentle, 2, 0.0, 3),
    k("Enemy_Tektite_Red", Class::Any, 3, 0.0, 4),
    k("Enemy_Tektite_Blue", Class::Any, 2, 0.0, 3),
    k("Enemy_Skullwalltula", Class::Any, 1, 0.0, 3),
    k("Enemy_Keese", Class::Fly, 3, 3.5, 5),
    k("Enemy_Keese_Ice", Class::Fly, 1, 3.5, 4),
    k("Enemy_Keese_Fire", Class::Fly, 3, 3.0, 1),
    k("Enemy_Guay_Fixed", Class::Fly, 2, 6.0, 4),
    k("Enemy_Poe", Class::Fly, 2, 0.0, 2),
    k("Enemy_Bubble_Green", Class::Fly, 1, 1.5, 2),
    k("Enemy_Bubble_Red", Class::Fly, 1, 1.5, 2),
    k("Enemy_Shabom_AlwaysRespawn", Class::Fly, 1, 2.0, 3),
    k("Enemy_Biri", Class::Fly, 1, 2.0, 3),
    k("Enemy_Bari", Class::Fly, 2, 3.0, 2),
    k("Enemy_Octorok", Class::Water, 2, 0.0, 3),
    k("Enemy_ShellBlade", Class::Water, 2, 0.0, 1),
    k("Enemy_Stinger_UnderWater", Class::Water, 2, 0.0, 1),
    k("Enemy_Skulltula", Class::Ceiling, 2, 4.5, 1),
    k("Enemy_Wallmaster", Class::Ceiling, 2, 4.0, 1),
    k("Enemy_Leever_Fixed", Class::Sand, 3, 0.0, 4),
];

pub fn limits(c: Class) -> (f32, f32, f32) {
    match c {
        Class::Flat => (10.0, 2.0, 2.5),
        Class::Mini => (8.0, 3.0, 4.0),
        Class::Gentle => (20.0, 1.5, 2.0),
        Class::Any | Class::Sand => (32.0, 1.0, 1.0),
        Class::Fly => (45.0, 0.0, 3.0),
        Class::Ceiling => (20.0, 1.0, 1.5),
        Class::Water => (90.0, 0.0, 0.0),
    }
}

pub fn big(g: &str) -> bool {
    BIG.iter().any(|b| g.starts_with(b))
}

pub fn percher(g: &str) -> bool {
    PERCHERS.contains(&g)
}

pub fn kind(g: &str) -> Option<&'static Kind> {
    let g: &str = plain(g);
    KINDS.iter().find(|k| k.gyaml == g)
}

pub fn fighting(g: &str) -> bool {
    g.starts_with("Enemy_") && !FIGHT_SKIP.iter().any(|s| g.contains(s))
}

pub fn target(vanilla: usize, extra: i64, open: f32) -> usize {
    let m: f32 = (extra + 100) as f32 / 100.0;
    let by_count: f32 = vanilla as f32 * m;
    let by_room: f32 = if m > 2.0 { open / AREA_PER_FOE * (m - 2.0) / 8.0 } else { 0.0 };
    (by_count.max(by_room).round() as usize).min(MAP_CAP)
}

pub fn group_max(extra: i64) -> u32 {
    let m: i64 = (extra + 100) / 100;
    if m < 5 { 1 } else { (1 + (m - 3) / 2) as u32 }
}

pub fn mini_cap(extra: i64) -> usize {
    let m: i64 = (extra + 100) / 100;
    if m < 5 { 0 } else { (m - 4) as usize }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub gyaml: String,
    pub class: Class,
    pub at: [f32; 3],
    pub yaw: f32,
    pub room: Option<i32>,
    pub floor: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub target: usize,
    pub spots: Vec<Spot>,
    pub moving: usize,
    pub underwater: usize,
    pub mix: Mix,
    pub room_caps: BTreeMap<i32, usize>,
}

pub const RESHUFFLE_EXTRA: i64 = 900;
pub const SHARES: [&str; 3] = ["ground", "air", "water"];
pub const CLOSE_RUN: usize = TRIES * 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub count: usize,
    pub goal: Vec<[f32; 3]>,
    pub others: Vec<[f32; 3]>,
    pub rooms: Vec<i32>,
    pub sides: Vec<Vec<String>>,
    pub water: Vec<[f32; 3]>,
}

pub fn room_cap(area: f32) -> usize {
    if !area.is_finite() || area <= 0.0 {
        return ROOM_CAP;
    }
    ((area / AREA_PER_FOE).floor() as usize).max(ROOM_CAP)
}

pub fn room_full(used: &BTreeMap<i32, usize>, caps: &BTreeMap<i32, usize>, r: Option<i32>) -> bool {
    r.is_some_and(|r| used.get(&r).copied().unwrap_or(0) >= caps.get(&r).copied().unwrap_or(ROOM_CAP))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mix {
    pub vanilla: [usize; 3],
    pub want: [usize; 3],
    pub placed: [usize; 3],
    pub closed: [bool; 3],
}

pub fn share_of(c: Class) -> usize {
    match c {
        Class::Fly | Class::Ceiling => 1,
        Class::Water => 2,
        _ => 0,
    }
}

pub fn layer(g: &Ground, p: [f32; 3]) -> usize {
    match g.floor_near(p[0], p[1], p[2], 1.0, 30.0) {
        Some((y, _)) if (p[1] - y).abs() <= 1.0 => 0,
        Some(_) => 1,
        None => 2,
    }
}

pub fn mix_of(g: &Ground, goal: &[[f32; 3]]) -> [usize; 3] {
    let mut m: [usize; 3] = [0; 3];
    for p in goal {
        m[layer(g, *p)] += 1;
    }
    m
}

pub fn split(n: usize, w: [usize; 3]) -> [usize; 3] {
    let total: usize = w.iter().sum();
    if total == 0 {
        return [n, 0, 0];
    }
    let mut out: [usize; 3] = [0; 3];
    for i in 0..3 {
        out[i] = n * w[i] / total;
    }
    let mut order: Vec<usize> = (0..3).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(n * w[*i] % total), *i));
    let short: usize = n - out.iter().sum::<usize>();
    for i in order.into_iter().take(short) {
        out[i] += 1;
    }
    out
}

pub struct Shares {
    pub mix: Mix,
    runs: [usize; 3],
    sides: Vec<std::collections::BTreeSet<String>>,
    last: Option<(usize, usize)>,
}

pub fn reshuffle_weights(vanilla: [usize; 3], has: [bool; 3]) -> [usize; 3] {
    let base_raw: [usize; 3] = [0, 1, 2].map(|i| if has[i] { RESHUFFLE_BASE_SHARES[i] } else { 0 });
    let base_sum: usize = base_raw.iter().sum();
    let van_raw: [usize; 3] = [0, 1, 2].map(|i| if has[i] { vanilla[i] } else { 0 });
    let van_sum: usize = van_raw.iter().sum();
    if base_sum == 0 {
        return [0; 3];
    }
    if van_sum == 0 {
        return base_raw;
    }
    [0, 1, 2].map(|i| {
        if !has[i] {
            0
        } else {
            let v: usize = van_raw[i] * 1000 / van_sum;
            let b: usize = base_raw[i] * 1000 / base_sum;
            v * RESHUFFLE_VANILLA_WEIGHT + b * RESHUFFLE_BASE_WEIGHT
        }
    })
}

impl Shares {
    pub fn for_reshuffle(vanilla: [usize; 3], want: usize, has: [bool; 3], sides: &[Vec<String>]) -> Shares {
        let w: [usize; 3] = reshuffle_weights(vanilla, has);
        let mix: Mix = Mix { vanilla, want: split(want, w), ..Mix::default() };
        let mut s: Shares = Shares { mix, runs: [0; 3], sides: sides.iter().map(|v| v.iter().cloned().collect()).collect(), last: None };
        for (i, h) in has.iter().enumerate() {
            if !h {
                s.close(i);
            }
        }
        s
    }

    pub fn need(&self, s: usize) -> usize {
        self.mix.want[s].saturating_sub(self.mix.placed[s])
    }

    pub fn close(&mut self, s: usize) {
        if self.mix.closed[s] {
            return;
        }
        self.mix.closed[s] = true;
        let left: usize = self.need(s);
        self.mix.want[s] = self.mix.placed[s];
        let open: [bool; 3] = self.mix.closed.map(|c| !c);
        let mut w: [usize; 3] = [0; 3];
        for i in 0..3 {
            w[i] = if open[i] { self.mix.vanilla[i] } else { 0 };
        }
        if w.iter().sum::<usize>() == 0 {
            w = open.map(usize::from);
        }
        if w.iter().sum::<usize>() == 0 {
            return;
        }
        let more: [usize; 3] = split(left, w);
        for i in 0..3 {
            self.mix.want[i] += more[i];
        }
    }

    pub fn admits(&self, g: &str) -> bool {
        self.sides.iter().all(|s| crate::crowd::admits(&s.iter().map(String::as_str).collect(), g))
    }

    pub fn allows(&self, k: &Kind) -> bool {
        let s: usize = share_of(k.class);
        !self.mix.closed[s] && self.need(s) > 0 && self.admits(k.gyaml)
    }

    pub fn picked(&mut self, k: &Kind, n: usize) {
        self.last = Some((share_of(k.class), n));
    }

    pub fn reset_runs(&mut self) {
        self.runs = [0; 3];
        self.last = None;
    }

    pub fn stalled(&self, limit: usize) -> bool {
        (0..3).all(|i| self.mix.closed[i] || self.need(i) == 0 || self.runs[i] >= limit)
    }

    pub fn tick_with(&mut self, n: usize, may_close: bool) {
        let Some((s, was)) = self.last.take() else {
            return;
        };
        if n > was {
            self.mix.placed[s] += n - was;
            self.runs[s] = 0;
        } else {
            self.runs[s] += 1;
            if may_close && self.runs[s] >= CLOSE_RUN {
                self.close(s);
            }
        }
    }

    pub fn took(&mut self, k: &Kind) {
        for s in self.sides.iter_mut() {
            s.extend(crate::crowd::loads(k.gyaml).into_iter().map(str::to_string));
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    pub key: i64,
    pub vanilla: usize,
    pub ground_cap: usize,
    pub air_cap: usize,
    pub limit: usize,
    pub ground: usize,
    pub air: usize,
    pub total: usize,
}

impl Area {
    pub fn room_for(&self, c: Class) -> bool {
        self.total < self.limit && if c == Class::Fly { self.air < self.air_cap } else { c == Class::Water || self.ground < self.ground_cap }
    }

    pub fn take(&mut self, c: Class) {
        self.total += 1;
        if c == Class::Fly {
            self.air += 1;
        } else if c != Class::Water {
            self.ground += 1;
        }
    }
}

pub fn area_target(vanilla: usize, extra: i64, usable: f32) -> usize {
    let m: f32 = (extra + 100) as f32 / 100.0;
    if vanilla > 0 {
        return (vanilla as f32 * m).round() as usize;
    }
    if m > 2.0 { (usable / AREA_PER_FOE * (m - 2.0) / 8.0).floor() as usize } else { 0 }
}

struct Scene {
    map: String,
    acts: Vec<(usize, Node)>,
    vanilla: usize,
}

struct Ctx<'a> {
    g: &'a Ground,
    lived: Vec<bool>,
    avoid: Vec<([f32; 3], f32)>,
    foes: Vec<[f32; 3]>,
    rooms: Vec<([f32; 3], i32)>,
    banned: Vec<i32>,
    dungeon: bool,
    water: Vec<[f32; 3]>,
    cum: Vec<(f32, u32)>,
    walk: Vec<(f32, u32)>,
    props: Map<(i32, i32), Vec<[f32; 3]>>,
    reach: Vec<bool>,
}

pub fn cell(p: [f32; 3]) -> (i32, i32) {
    ((p[0] / PROP_REACH).floor() as i32, (p[2] / PROP_REACH).floor() as i32)
}

pub fn near_prop(props: &Map<(i32, i32), Vec<[f32; 3]>>, p: [f32; 3]) -> bool {
    let c: (i32, i32) = cell(p);
    for x in c.0 - 1..=c.0 + 1 {
        for z in c.1 - 1..=c.1 + 1 {
            if props.get(&(x, z)).is_some_and(|v| v.iter().any(|q| (q[0] - p[0]).hypot(q[2] - p[2]) < PROP_REACH && (q[1] - p[1]).abs() < PROP_BAND)) {
                return true;
            }
        }
    }
    false
}

pub fn centre(p: &[[f32; 3]]) -> [f32; 3] {
    let n: f32 = p.len().max(1) as f32;
    [p.iter().map(|v| v[0]).sum::<f32>() / n, p.iter().map(|v| v[1]).sum::<f32>() / n, p.iter().map(|v| v[2]).sum::<f32>() / n]
}

pub struct Crowd {
    pub pts: Vec<[f32; 3]>,
    pub n: Vec<usize>,
    pub far: Vec<usize>,
    pub arrivals: Vec<[f32; 3]>,
    pub zone: Vec<Vec<f32>>,
}

pub fn calm(k: &Kind) -> bool {
    CALM.contains(&k.gyaml)
}

pub fn flat_gap(a: [f32; 3], p: [f32; 3]) -> Option<f32> {
    if (a[1] - p[1]).abs() >= SAFE_BAND {
        return None;
    }
    Some((a[0] - p[0]).hypot(a[2] - p[2]))
}

pub fn open_arc(angles: &[f32]) -> f32 {
    if angles.is_empty() {
        return 360.0;
    }
    let mut v: Vec<f32> = angles.iter().map(|a| a.rem_euclid(360.0)).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    let mut best: f32 = v[0] + 360.0 - v[v.len() - 1];
    for w in v.windows(2) {
        best = best.max(w[1] - w[0]);
    }
    best
}

pub fn bearing(a: [f32; 3], p: [f32; 3]) -> f32 {
    (p[2] - a[2]).atan2(p[0] - a[0]).to_degrees()
}

pub fn nearest_arrival(arrivals: &[[f32; 3]], p: [f32; 3]) -> f32 {
    arrivals.iter().filter_map(|a| flat_gap(*a, p)).fold(f32::MAX, f32::min)
}

impl Crowd {
    pub fn new(pts: &[[f32; 3]]) -> Crowd {
        let n: Vec<usize> = pts.iter().map(|p| pts.iter().filter(|q| near(*p, **q) < CLUSTER_RADIUS).count()).collect();
        let far: Vec<usize> = pts.iter().map(|p| pts.iter().filter(|q| near(*p, **q) < ACTIVE_RADIUS).count()).collect();
        Crowd { pts: pts.to_vec(), n, far, arrivals: Vec::new(), zone: Vec::new() }
    }

    pub fn with_arrivals(mut self, a: Vec<[f32; 3]>) -> Crowd {
        self.zone = vec![Vec::new(); a.len()];
        self.arrivals = a;
        self
    }

    pub fn safe(&self, k: &Kind, p: [f32; 3]) -> bool {
        for (i, a) in self.arrivals.iter().enumerate() {
            let Some(d) = flat_gap(*a, p) else {
                continue;
            };
            if d < SAFE_CLEAR {
                return false;
            }
            if d < SAFE_WIDE {
                if !calm(k) || self.zone[i].len() >= SAFE_FEW {
                    return false;
                }
                let mut v: Vec<f32> = self.zone[i].clone();
                v.push(bearing(*a, p));
                if open_arc(&v) < SAFE_ARC {
                    return false;
                }
            }
        }
        true
    }

    pub fn fits_with(&self, p: [f32; 3], g0: usize, gap: f32, space: f32, cap: usize) -> bool {
        let mut close: usize = 0;
        let mut wide: usize = 0;
        for (i, q) in self.pts.iter().enumerate() {
            let d: f32 = near(*q, p);
            if d < if i >= g0 { gap } else { space } {
                return false;
            }
            if d < CLUSTER_RADIUS {
                if self.n[i] >= cap {
                    return false;
                }
                close += 1;
            }
            if d < ACTIVE_RADIUS {
                if self.far[i] >= ACTIVE_CAP {
                    return false;
                }
                wide += 1;
            }
        }
        close < cap && wide < ACTIVE_CAP
    }

    pub fn add(&mut self, p: [f32; 3]) {
        let mut close: usize = 1;
        let mut wide: usize = 1;
        for (i, q) in self.pts.iter().enumerate() {
            let d: f32 = near(*q, p);
            if d < CLUSTER_RADIUS {
                self.n[i] += 1;
                close += 1;
            }
            if d < ACTIVE_RADIUS {
                self.far[i] += 1;
                wide += 1;
            }
        }
        self.pts.push(p);
        self.n.push(close);
        self.far.push(wide);
        for (i, a) in self.arrivals.iter().enumerate() {
            if flat_gap(*a, p).is_some_and(|d| d < SAFE_WIDE) {
                self.zone[i].push(bearing(*a, p));
            }
        }
    }
}

pub fn lift_of(k: &Kind, dungeon: bool) -> f32 {
    if dungeon && k.class == Class::Fly { k.lift.min(DUNGEON_LIFT) } else { k.lift }
}

fn unit(rng: &mut Rng) -> f32 {
    rng.below(GRAIN) as f32 / GRAIN as f32
}

fn near(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2]).hypot(a[1] - b[1])
}

pub fn room_near(rooms: &[([f32; 3], i32)], p: [f32; 3]) -> Option<i32> {
    rooms.iter().filter(|r| (r.0[1] - p[1]).abs() < ROOM_BAND).map(|r| ((r.0[0] - p[0]).hypot(r.0[2] - p[2]), r.1)).filter(|r| r.0 < ROOM_REACH).min_by(|a, b| a.0.total_cmp(&b.0)).map(|r| r.1)
}

impl Ctx<'_> {
    fn room_at(&self, p: [f32; 3]) -> Option<i32> {
        room_near(&self.rooms, p)
    }

    fn free_with(&self, crowd: &Crowd, k: &Kind, p: [f32; 3], g0: usize, gap: f32, space: f32, cap: usize) -> bool {
        if !crowd.safe(k, p) {
            return false;
        }
        if self.avoid.iter().any(|(a, r)| near(*a, p) < *r) {
            return false;
        }
        crowd.fits_with(p, g0, gap, space, cap)
    }

    fn ground(&self, p: [f32; 3], face: u32, c: Class) -> bool {
        let f: &ground::Face = &self.g.faces[face as usize];
        let (slope, ring, clear): (f32, f32, f32) = limits(c);
        if !self.lived[f.patch as usize] || f.area > MAX_FACE || self.g.patch_area[f.patch as usize] < MIN_PATCH || f.slope > slope || self.g.clear(p) < clear {
            return false;
        }
        if !matches!(c, Class::Fly | Class::Water) && !self.g.tiles && !self.reach[f.patch as usize] {
            return false;
        }
        self.g.steep(p, ring).is_some_and(|s| s <= slope)
    }

    fn key(&self, r: Option<i32>, face: u32) -> i64 {
        match r {
            Some(r) if self.dungeon => r as i64,
            _ => OUTDOOR + self.g.faces[face as usize].patch as i64,
        }
    }

    fn settle(&self, k: &Kind, p: [f32; 3], face: u32) -> Option<([f32; 3], Option<i32>, i64)> {
        if !self.ground(p, face, k.class) || !near_prop(&self.props, p) {
            return None;
        }
        let r: Option<i32> = self.room_at(p);
        if self.dungeon && (r.is_none() || r.is_some_and(|r| self.banned.contains(&r))) {
            return None;
        }
        Some(([p[0], p[1] + lift_of(k, self.dungeon), p[2]], r, self.key(r, face)))
    }

    fn perch(&self, p: [f32; 3], lift: f32) -> Option<([f32; 3], Option<i32>, i64)> {
        let (y, face): (f32, u32) = self.g.floor_near(p[0], p[1] + 0.5, p[2], 1.5, 6.0)?;
        let f: &ground::Face = &self.g.faces[face as usize];
        if !self.lived[f.patch as usize] || self.g.patch_area[f.patch as usize] < MIN_PATCH || !near_prop(&self.props, p) {
            return None;
        }
        let r: Option<i32> = self.room_at(p);
        if self.dungeon && (r.is_none() || r.is_some_and(|r| self.banned.contains(&r))) {
            return None;
        }
        Some(([p[0], y + lift, p[2]], r, self.key(r, face)))
    }

    fn pick(&self, rng: &mut Rng, walks: bool) -> Option<([f32; 3], u32)> {
        let cum: &[(f32, u32)] = if walks && !self.walk.is_empty() { &self.walk } else { &self.cum };
        let total: f32 = cum.last()?.0;
        let t: f32 = unit(rng) * total;
        let i: usize = cum.partition_point(|c| c.0 < t).min(cum.len() - 1);
        let f: u32 = cum[i].1;
        Some((self.g.point_in(f as usize, rng), f))
    }

    fn wet_at(&self, k: &Kind, p: [f32; 3], asked: bool, under: Option<&UnderWater>) -> Option<[f32; 3]> {
        if asked && under.is_some_and(|f| !f([p[0], p[1] - 0.2, p[2]])) {
            return None;
        }
        if self.g.roof(p, WATER_ROOF) {
            return None;
        }
        if k.gyaml == "Enemy_ShellBlade" {
            let (y, _): (f32, u32) = self.g.floor_near(p[0], p[1] - 0.5, p[2], 0.0, 25.0)?;
            if p[1] - y < 1.0 {
                return None;
            }
            return Some([p[0], y, p[2]]);
        }
        if k.gyaml == "Enemy_Stinger_UnderWater" {
            let (y, _): (f32, u32) = self.g.floor_near(p[0], p[1] - 0.5, p[2], 0.0, 25.0)?;
            let depth: f32 = p[1] - y;
            if depth < 1.2 {
                return None;
            }
            let at_y: f32 = if depth >= 3.0 { p[1] - 1.5 } else { y + depth * 0.5 };
            return Some([p[0], at_y, p[2]]);
        }
        let dry: f32 = if asked { RESHUFFLE_WATER_DRY } else { WATER_DRY };
        if self.g.floor_near(p[0], p[1], p[2], dry, dry).is_some() || !self.open_water_with(p, asked) {
            return None;
        }
        Some(p)
    }

    fn wet(&self, k: &Kind, rng: &mut Rng, asked: bool, under: Option<&UnderWater>) -> Option<[f32; 3]> {
        if self.water.is_empty() {
            return None;
        }
        let a: [f32; 3] = self.water[rng.below(self.water.len() as u64) as usize];
        let reach: (f32, f32) = if asked { RESHUFFLE_WATER_REACH } else { WATER_REACH };
        let d: f32 = reach.0 + unit(rng) * (reach.1 - reach.0);
        let t: f32 = unit(rng) * std::f32::consts::TAU;
        let p: [f32; 3] = [a[0] + d * t.cos(), a[1], a[2] + d * t.sin()];
        self.wet_at(k, p, asked, under)
    }

    fn open_water_with(&self, p: [f32; 3], asked: bool) -> bool {
        let reach: f32 = if self.dungeon {
            WATER_SHORE_ROOFED
        } else if asked {
            RESHUFFLE_WATER_SHORE_OPEN
        } else {
            WATER_SHORE_OPEN
        };
        self.g.shore(p, reach) <= reach && !self.g.roof(p, WATER_ROOF)
    }
}

fn pick_kind<'a>(pool: &'a [(&'static Kind, u32)], rng: &mut Rng) -> Option<&'a (&'static Kind, u32)> {
    let total: u64 = pool.iter().map(|p| p.1 as u64).sum();
    if total == 0 {
        return None;
    }
    let mut t: u64 = rng.below(total);
    for p in pool {
        if t < p.1 as u64 {
            return Some(p);
        }
        t -= p.1 as u64;
    }
    None
}

pub fn floor_of(k: &Kind, at: [f32; 3], dungeon: bool) -> f32 {
    if k.class == Class::Water { at[1] } else { at[1] - lift_of(k, dungeon) }
}

pub type UnderWater<'a> = dyn Fn([f32; 3]) -> bool + 'a;

fn moves(mv: Option<&Mv>, k: &Kind, at: [f32; 3], dungeon: bool) -> bool {
    mv.is_some_and(|m| mg::moving_surface(m, at, floor_of(k, at, dungeon)).is_some())
}

fn submerged(under: Option<&UnderWater>, k: &Kind, at: [f32; 3]) -> bool {
    share_of(k.class) == 0 && under.is_some_and(|f| f(at))
}

fn walks(k: &Kind, asked: bool) -> bool {
    asked && !matches!(k.class, Class::Fly | Class::Water)
}

pub fn walkable(g: &Ground, cum: &[(f32, u32)], reach: &[bool], rooms: &[([f32; 3], i32)], banned: &[i32], dungeon: bool) -> Vec<(f32, u32)> {
    let mut out: Vec<(f32, u32)> = Vec::new();
    let mut run: f32 = 0.0;
    for (_, i) in cum {
        let f: &ground::Face = &g.faces[*i as usize];
        let r: Option<i32> = room_near(rooms, centre(&f.pts));
        if !(g.tiles || reach[f.patch as usize]) || (dungeon && r.is_none_or(|r| banned.contains(&r))) {
            continue;
        }
        run += f.area;
        out.push((run, *i));
    }
    out
}

pub fn spare_new(cap: usize, taken: usize, s: usize, open: [bool; 3], covered: [bool; 3]) -> bool {
    let spare: usize = cap.saturating_sub(taken);
    if !covered[s] {
        return spare > 0;
    }
    spare > (0..3).filter(|i| *i != s && open[*i] && !covered[*i]).count()
}

fn plan_map(sc: &Scene, g: &Ground, extra: i64, seed: &str, seen: &mut Map<u64, u32>, mv: Option<&Mv>, ask: Option<&Ask>, under: Option<&UnderWater>) -> Plan {
    let m: i64 = (extra + 100) / 100;
    let mut rng: Rng = Rng::from_text(&format!("{seed}|{SALT}|{}|{extra}", sc.map));
    let mut foes: Vec<[f32; 3]> = Vec::new();
    let mut avoid: Vec<([f32; 3], f32)> = Vec::new();
    let mut rooms: Vec<([f32; 3], i32)> = Vec::new();
    let mut banned: Vec<i32> = Vec::new();
    let mut water: Vec<[f32; 3]> = Vec::new();
    let mut homes: BTreeMap<&str, Vec<[f32; 3]>> = BTreeMap::new();
    let mut lives: Vec<u32> = vec![0; g.patch_area.len()];
    let mut arrivals: Vec<[f32; 3]> = Vec::new();
    let mut props: Map<(i32, i32), Vec<[f32; 3]>> = Map::new();
    let mut trees: Vec<[f32; 3]> = Vec::new();
    let mut sights: Vec<[f32; 3]> = Vec::new();
    let mut bigs: Vec<[f32; 3]> = Vec::new();
    let mut knights: usize = 0;
    let mut blastable: bool = NO_BLASTERS.contains(&sc.map.as_str());
    let mut walkers: Vec<[f32; 3]> = Vec::new();
    for (_, a) in &sc.acts {
        let Some(p) = pos(a) else {
            continue;
        };
        let origin: bool = p[0].abs() < 0.01 && p[2].abs() < 0.01;
        let n: &str = gyaml(a);
        if fighting(n) {
            foes.push(p);
            if !kind(n).is_some_and(|k| matches!(k.class, Class::Fly | Class::Water | Class::Ceiling)) {
                walkers.push(p);
            }
        }
        if big(n) {
            bigs.push(p);
        }
        if n.starts_with(KNIGHT_PREFIX) {
            knights += 1;
        }
        if BLASTABLE.iter().any(|b| n.contains(b)) {
            blastable = true;
        }
        if !origin && n.contains(PERCH_TREE) {
            trees.push(p);
        }
        if !origin && SIGHTS.iter().any(|x| n.contains(x)) {
            sights.push(p);
        }
        if let Some(k) = kind(n) {
            homes.entry(k.gyaml).or_default().push(p);
        }
        if n == "Enemy_Octorok" {
            water.push(p);
        }
        let named: bool = n == ARRIVAL_ANCHOR && a.get("Name").and_then(|v| v.as_str()).is_some_and(|t| ARRIVAL_NAMES.iter().any(|x| t.starts_with(x)));
        if (ARRIVALS.contains(&n) || named) && !origin {
            arrivals.push(p);
        }
        if let Some((_, r)) = AVOID.iter().find(|(s, _)| n.contains(s)) {
            avoid.push((p, *r));
        }
        if let Some(r) = room(a) {
            rooms.push((p, r));
            if BOSSY.iter().any(|b| n.starts_with(b)) {
                banned.push(r);
            }
        }
        if origin || n.starts_with("Area") {
            continue;
        }
        if !SCENERY.iter().any(|x| n.starts_with(x)) {
            props.entry(cell(p)).or_default().push(p);
        }
        if !n.starts_with("Land_") {
            if let Some((_, f)) = g.floor_near(p[0], p[1], p[2], LIVED, LIVED) {
                lives[g.faces[f as usize].patch as usize] += 1;
            }
        }
    }
    if let Some(a) = ask {
        foes.extend(a.others.iter().copied());
        water.extend(a.water.iter().copied());
    }
    let lived: Vec<bool> = lives.iter().map(|n| *n >= LIVED_MIN).collect();
    let propped = |p: [f32; 3]| -> bool { near_prop(&props, p) };
    let dungeon: bool = !rooms.is_empty();
    let mut cum: Vec<(f32, u32)> = Vec::new();
    let mut run: f32 = 0.0;
    for (i, f) in g.faces.iter().enumerate() {
        if lived[f.patch as usize] && f.area <= MAX_FACE && g.patch_area[f.patch as usize] >= MIN_PATCH && f.slope <= limits(Class::Fly).0 && propped(centre(&f.pts)) {
            run += f.area;
            cum.push((run, i as u32));
        }
    }
    let open: f32 = cum.iter().map(|c| &g.faces[c.1 as usize]).filter(|f| f.slope < 10.0).map(|f| f.area).sum();
    let mut reach: Vec<bool> = vec![false; g.patch_area.len()];
    for p in arrivals.iter().chain(walkers.iter()) {
        if let Some((_, f)) = g.floor_near(p[0], p[1], p[2], 1.0, 3.0) {
            reach[g.faces[f as usize].patch as usize] = true;
        }
    }
    let perches: Vec<([f32; 3], f32)> = if dungeon {
        g.walls.iter().map(|w| ([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0, (w[0][2] + w[1][2]) / 2.0], PERCH_WALL_LIFT)).collect()
    } else {
        trees.iter().map(|t| (*t, PERCH_LIFT)).collect()
    };
    let walk: Vec<(f32, u32)> = if ask.is_some() { walkable(g, &cum, &reach, &rooms, &banned, dungeon) } else { Vec::new() };
    let ctx: Ctx = Ctx { g, lived, avoid, foes, rooms, banned, dungeon, water, cum, walk, props, reach };
    let before: usize = ctx.foes.len();
    let goal: usize = target(sc.vanilla, extra, open);
    let mut plan: Plan = Plan { target: goal, spots: Vec::new(), moving: 0, underwater: 0, mix: Mix::default(), room_caps: BTreeMap::new() };
    if let Some(a) = ask {
        plan.mix.vanilla = mix_of(g, &a.goal);
    }
    let mut areas: BTreeMap<i64, Area> = BTreeMap::new();
    let mut usable: BTreeMap<i64, (f32, f32)> = BTreeMap::new();
    for (_, f) in &ctx.cum {
        let face: &ground::Face = &g.faces[*f as usize];
        let c: [f32; 3] = centre(&face.pts);
        if nearest_arrival(&arrivals, c) < SAFE_CLEAR {
            continue;
        }
        let r: Option<i32> = ctx.room_at(c);
        if dungeon && (r.is_none() || r.is_some_and(|r| ctx.banned.contains(&r))) {
            continue;
        }
        let u: &mut (f32, f32) = usable.entry(ctx.key(r, *f)).or_insert((0.0, 0.0));
        u.1 += face.area;
        if face.slope <= limits(Class::Gentle).0 {
            u.0 += face.area;
        }
    }
    for (key, (ug, ua)) in &usable {
        areas.insert(*key, Area { key: *key, ground_cap: (ug / GROUND_AREA) as usize, air_cap: (ua / AIR_AREA) as usize, ..Area::default() });
        if dungeon {
            plan.room_caps.insert(*key as i32, room_cap(*ua));
        }
    }
    areas.insert(WATER_KEY, Area { key: WATER_KEY, ..Area::default() });
    for p in &ctx.foes {
        let hit: Option<(f32, u32)> = g.floor_near(p[0], p[1], p[2], 1.0, 30.0);
        let r: Option<i32> = ctx.room_at(*p);
        let key: i64 = match (hit, r) {
            (Some((_, f)), _) => ctx.key(r, f),
            (None, Some(r)) if dungeon => r as i64,
            _ => WATER_KEY,
        };
        let a: &mut Area = areas.entry(key).or_insert(Area { key, ..Area::default() });
        a.vanilla += 1;
        a.total += 1;
        match hit {
            Some((y, _)) if (p[1] - y).abs() <= 1.0 => a.ground += 1,
            Some(_) => a.air += 1,
            None => {}
        }
    }
    for a in areas.values_mut() {
        let ug: f32 = usable.get(&a.key).map(|u| u.0).unwrap_or(0.0);
        a.limit = if a.key == WATER_KEY { a.vanilla + WATER_PER_ANCHOR * ctx.water.len() } else { area_target(a.vanilla, extra, ug).min(a.ground_cap + a.air_cap).max(a.vanilla) };
    }
    let room: usize = areas.values().map(|a| a.limit.saturating_sub(a.total)).sum();
    let want: usize = match ask {
        Some(a) => a.count.min(MAP_CAP.saturating_sub(before)).min(room),
        None => goal.saturating_sub(before).min(room),
    };
    if ask.is_some() {
        plan.target = want;
    }
    if want == 0 {
        return plan;
    }
    let local = |k: &Kind| -> bool { homes.contains_key(k.gyaml) };
    let sand: bool = SAND_MAPS.contains(&sc.map.as_str());
    let rising: bool = RISING_WATER.contains(&sc.map.as_str());
    let mut pool: Vec<(&'static Kind, u32)> = Vec::new();
    for k in KINDS {
        let home: bool = local(k);
        let fits: bool = match k.class {
            Class::Sand => sand && ask.is_none(),
            Class::Water => !ctx.water.is_empty() && (ask.is_some() || k.gyaml == "Enemy_Octorok"),
            Class::Ceiling => dungeon,
            Class::Fly => !(k.gyaml == "Enemy_Guay_Fixed" && dungeon) && (ask.is_some() || k.gyaml != "Enemy_Bari"),
            Class::Mini => m >= 5 && !NO_MINIBOSS.contains(&sc.map.as_str()) && !rising,
            _ => (!rising || home) && !(k.gyaml == "Enemy_Peahat" && dungeon) && (ask.is_some() || !matches!(k.gyaml, "Enemy_Peahat" | "Enemy_Freezard" | "Enemy_Spike" | "Enemy_Gibdo")),
        };
        if !fits || (HOME_ONLY.contains(&k.gyaml) && !home) || (BLASTERS.contains(&k.gyaml) && blastable && (!home || NO_BLASTERS.contains(&sc.map.as_str()))) || (percher(k.gyaml) && perches.is_empty()) {
            continue;
        }
        let w: u32 = if home {
            k.fun * LOCAL_WEIGHT
        } else if m >= 5 || (m >= 3 && matches!(k.gyaml, "Enemy_Keese" | "Enemy_Guay_Fixed" | "Enemy_Octorok")) {
            k.fun
        } else {
            0
        };
        if w > 0 {
            pool.push((k, w));
        }
    }
    let mut sh: Option<Shares> = ask.map(|a| {
        let has: [bool; 3] = [0, 1, 2].map(|s| pool.iter().any(|(k, _)| share_of(k.class) == s));
        Shares::for_reshuffle(plan.mix.vanilla, want, has, &a.sides)
    });
    let mut crowd: Crowd = Crowd::new(&ctx.foes).with_arrivals(arrivals.clone());
    let gmax: u32 = group_max(extra);
    let mini: usize = mini_cap(extra);
    let mut minis: usize = 0;
    let mut news: Vec<&str> = Vec::new();
    let mut tries: usize = 0;
    let mut used: BTreeMap<i32, usize> = BTreeMap::new();
    for rm in ask.map_or(&[][..], |a| a.rooms.as_slice()) {
        *used.entry(*rm).or_insert(0) += 1;
    }
    let stages: &[(f32, f32, usize)] = if ask.is_some() { &SPREAD_STAGES } else { &[(SPACING, GROUP_SPACING, CLUSTER_CAP)] };
    let max_tries: usize = want * TRIES;
    for (si, &(space, ggap, cap)) in stages.iter().enumerate() {
        let last_stage: bool = si + 1 == stages.len();
        let stage_limit: usize = if last_stage { max_tries } else { tries + (max_tries / stages.len()).max(1) };
        if let Some(s) = sh.as_mut() {
            s.reset_runs();
        }
        while plan.spots.len() < want && tries < stage_limit {
            tries += 1;
            if let Some(s) = sh.as_mut() {
                s.tick_with(plan.spots.len(), last_stage);
                if !last_stage && s.stalled(SPREAD_STAGE_RUN) {
                    break;
                }
            }
            let knight_cap: usize = if sc.map.starts_with("HyruleField") { KNIGHTS_FIELD } else { KNIGHTS_ELSEWHERE };
            let open: [bool; 3] = sh.as_ref().map_or([false; 3], |s| [0, 1, 2].map(|i| !s.mix.closed[i] && s.need(i) > 0));
            let covered: [bool; 3] = [0, 1, 2].map(|i| pool.iter().any(|(k, _)| share_of(k.class) == i && (local(k) || news.contains(&k.gyaml))));
            let usable = |k: &Kind| -> bool { (k.class != Class::Mini || minis < mini) && (!k.gyaml.starts_with(KNIGHT_PREFIX) || knights < knight_cap) && (ask.is_some() || local(k) || news.contains(&k.gyaml) || spare_new(NEW_KINDS_CAP, news.len(), share_of(k.class), open, covered)) };
            if let Some(s) = sh.as_mut() {
                for i in 0..3 {
                    if !s.mix.closed[i] && s.need(i) > 0 && !pool.iter().any(|(k, _)| share_of(k.class) == i && usable(k) && s.allows(k)) {
                        s.close(i);
                    }
                }
            }
            let live: Vec<(&'static Kind, u32)> = pool.iter().filter(|(k, _)| usable(k) && sh.as_ref().is_none_or(|s| s.allows(k))).copied().collect();
            let Some(&(k, _)) = pick_kind(&live, &mut rng) else {
                break;
            };
            if let Some(s) = sh.as_mut() {
                s.picked(k, plan.spots.len());
            }
            let room_left: usize = sh.as_ref().map_or(usize::MAX, |s| s.need(share_of(k.class)));
            let home: bool = local(k);
            let tough: bool = big(k.gyaml) || k.class == Class::Mini;
            let open_why: &'static str = if home { "open ground (own kind)" } else { "open ground (new kind)" };
            let perch_now: bool = percher(k.gyaml) && (ask.is_none() || dungeon || rng.below(100) < SPREAD_PERCH_SHARE);
            let guard_share: u64 = if ask.is_some() { SPREAD_GUARD_SHARE } else { GUARD_SHARE };
            let (anchor, _): (Option<([f32; 3], Option<i32>, i64)>, &'static str) = if perch_now {
                let (b, _): ([f32; 3], f32) = perches[rng.below(perches.len() as u64) as usize];
                let lift: f32 = lift_of(k, dungeon);
                let t: f32 = unit(&mut rng) * std::f32::consts::TAU;
                (ctx.perch([b[0] + PERCH_NUDGE * t.cos(), b[1], b[2] + PERCH_NUDGE * t.sin()], lift), if dungeon { "perched by a wall" } else { "perched in a tree" })
            } else if tough && !sights.is_empty() && rng.below(100) < guard_share {
                let h: [f32; 3] = sights[rng.below(sights.len() as u64) as usize];
                let d: f32 = GUARD_REACH.0 + unit(&mut rng) * (GUARD_REACH.1 - GUARD_REACH.0);
                let t: f32 = unit(&mut rng) * std::f32::consts::TAU;
                let hit: Option<(f32, u32)> = g.floor_near(h[0] + d * t.cos(), h[1], h[2] + d * t.sin(), 4.0, 4.0);
                (hit.and_then(|(y, f)| ctx.settle(k, [h[0] + d * t.cos(), y, h[2] + d * t.sin()], f)), "guarding a landmark")
            } else if k.class == Class::Water {
                (ctx.wet(k, &mut rng, ask.is_some(), under).filter(|p| ctx.free_with(&crowd, k, *p, crowd.pts.len(), space, space, cap)).map(|p| (p, ctx.room_at(p), WATER_KEY)), "water near a vanilla Octorok")
            } else if ask.is_none() && home && rng.below(100) < NEAR_SHARE {
                let hs: &Vec<[f32; 3]> = &homes[k.gyaml];
                let h: [f32; 3] = hs[rng.below(hs.len() as u64) as usize];
                let d: f32 = NEAR_HOME.0 + unit(&mut rng) * (NEAR_HOME.1 - NEAR_HOME.0);
                let t: f32 = unit(&mut rng) * std::f32::consts::TAU;
                let base: f32 = h[1] - k.lift;
                let hit: Option<(f32, u32)> = g.floor_near(h[0] + d * t.cos(), base, h[2] + d * t.sin(), 2.0, 4.0);
                (hit.and_then(|(y, f)| ctx.settle(k, [h[0] + d * t.cos(), y, h[2] + d * t.sin()], f)), "near one of its own kind")
            } else {
                (ctx.pick(&mut rng, walks(k, ask.is_some())).and_then(|(p, f)| ctx.settle(k, p, f)), open_why)
            };
            let (anchor, _): (Option<([f32; 3], Option<i32>, i64)>, &'static str) = if anchor.is_none() && ask.is_some() && !perch_now && k.class != Class::Water {
                (ctx.pick(&mut rng, walks(k, true)).and_then(|(p, f)| ctx.settle(k, p, f)), open_why)
            } else {
                (anchor, open_why)
            };
            let Some((at, r, key)) = anchor else {
                continue;
            };
            if moves(mv, k, at, dungeon) {
                plan.moving += 1;
                continue;
            }
            if submerged(under, k, at) {
                plan.underwater += 1;
                continue;
            }
            if ask.is_some() && room_full(&used, &plan.room_caps, r) {
                continue;
            }
            if !areas.get(&key).is_some_and(|a| a.room_for(k.class)) || !ctx.free_with(&crowd, k, at, crowd.pts.len(), space, space, cap) {
                continue;
            }
            if big(k.gyaml) && bigs.iter().any(|b| near(*b, at) < BIG_GAP) {
                continue;
            }
            if big(k.gyaml) {
                bigs.push(at);
            }
            if k.gyaml.starts_with(KNIGHT_PREFIX) {
                knights += 1;
            }
            if let Some(a) = areas.get_mut(&key) {
                a.take(k.class);
            }
            if let Some(rm) = r.filter(|_| ask.is_some()) {
                *used.entry(rm).or_insert(0) += 1;
            }
            let g0: usize = crowd.pts.len();
            crowd.add(at);
            let group_cap: u32 = if ask.is_some() { k.group.min(SPREAD_GROUP_MAX).min(gmax) } else { k.group.min(gmax) };
            let size: u32 = if big(k.gyaml) || percher(k.gyaml) {
                1
            } else if group_cap > 1 { 1 + rng.below(group_cap as u64) as u32 } else { 1 };
            let greach: (f32, f32) = if ask.is_some() { SPREAD_GROUP_REACH } else { GROUP_REACH };
            let mut mine: Vec<[f32; 3]> = vec![at];
            let mut rs: Vec<Option<i32>> = vec![r];
            for _ in 0..size.saturating_sub(1) * 4 {
                if mine.len() as u32 >= size || plan.spots.len() + mine.len() >= want || mine.len() >= room_left {
                    break;
                }
                let d: f32 = greach.0 + unit(&mut rng) * (greach.1 - greach.0);
                let t: f32 = unit(&mut rng) * std::f32::consts::TAU;
                let q: [f32; 3] = [at[0] + d * t.cos(), at[1] - k.lift, at[2] + d * t.sin()];
                let got: Option<([f32; 3], Option<i32>, i64)> = if k.class == Class::Water {
                    ctx.wet_at(k, [q[0], at[1], q[2]], ask.is_some(), under).map(|p| (p, r, WATER_KEY))
                } else {
                    g.floor_near(q[0], q[1], q[2], 1.5, 1.5).and_then(|(y, f)| ctx.settle(k, [q[0], y, q[2]], f))
                };
                let Some((p, pr, pk)) = got else {
                    continue;
                };
                if moves(mv, k, p, dungeon) {
                    plan.moving += 1;
                    continue;
                }
                if submerged(under, k, p) {
                    plan.underwater += 1;
                    continue;
                }
                if pr != r || pk != key || !areas.get(&key).is_some_and(|a| a.room_for(k.class)) || !ctx.free_with(&crowd, k, p, g0, ggap, space, cap) {
                    continue;
                }
                if ask.is_some() && room_full(&used, &plan.room_caps, pr) {
                    continue;
                }
                if let Some(a) = areas.get_mut(&key) {
                    a.take(k.class);
                }
                if let Some(rm) = pr.filter(|_| ask.is_some()) {
                    *used.entry(rm).or_insert(0) += 1;
                }
                crowd.add(p);
                mine.push(p);
                rs.push(pr);
            }
            if !home && !news.contains(&k.gyaml) {
                news.push(k.gyaml);
            }
            if k.class == Class::Mini {
                minis += 1;
            }
            if let Some(s) = sh.as_mut() {
                s.took(k);
            }
            for (p, pr) in mine.into_iter().zip(rs) {
                let _hash: u64 = fresh(seen, &mut rng);
                let yaw: f32 = unit(&mut rng) * std::f32::consts::TAU;
                plan.spots.push(Spot { gyaml: k.gyaml.to_string(), class: k.class, at: p, yaw, room: pr, floor: if k.class == Class::Water { p[1] } else { p[1] - lift_of(k, dungeon) } });
            }
        }
        if let Some(s) = sh.as_mut() {
            s.tick_with(plan.spots.len(), last_stage);
        }
    }
    if let Some(s) = sh {
        plan.mix = s.mix;
    }
    plan
}

fn scene_of(rf: &mut Romfs, have: Have, map: &str) -> Res<Option<Scene>> {
    let mut sc: Option<Scene> = None;
    for f in ootrr_core::difficulty::extras::files(rf)? {
        if !f.ends_with(EXT) || !f.starts_with("Banc/") || f.starts_with(SKIP_DIR) || map_of(&f).as_deref() != Some(map) {
            continue;
        }
        let y: Byml = Byml::parse(&raw(rf, have, &f)?.0)?;
        let van: Byml = rf.read_byml(&f)?;
        let s: &mut Scene = sc.get_or_insert_with(|| Scene { map: map.to_string(), acts: Vec::new(), vanilla: 0 });
        s.vanilla += van.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter(|a| fighting(gyaml(a))).count();
        for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
            s.acts.push((0, a.clone()));
        }
    }
    Ok(sc)
}

pub fn reshuffle(rf: &mut Romfs, have: Have, map: &str, seed: &str, ask: &Ask, mv: Option<&Mv>, under: Option<&UnderWater>) -> Res<Option<Plan>> {
    if !wanted(map) {
        return Ok(None);
    }
    let Some(sc) = scene_of(rf, have, map)? else {
        return Ok(None);
    };
    let Some(g) = ground::load(rf, map)? else {
        return Ok(None);
    };
    let mut seen: Map<u64, u32> = Map::new();
    Ok(Some(plan_map(&sc, &g, RESHUFFLE_EXTRA, seed, &mut seen, mv, Some(ask), under)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reshuffle_split_keeps_the_count_and_follows_the_shares() {
        assert_eq!(split(10, [70, 25, 5]), [7, 3, 0]);
        assert_eq!(split(100, [70, 25, 5]), [70, 25, 5]);
        assert_eq!(split(7, [0, 0, 0]), [7, 0, 0]);
        assert_eq!(split(0, [3, 2, 1]), [0, 0, 0]);
        assert_eq!((share_of(Class::Fly), share_of(Class::Ceiling), share_of(Class::Water), share_of(Class::Mini), share_of(Class::Sand)), (1, 1, 2, 0, 0));
    }

    #[test]
    fn reshuffle_room_cap_scales_by_area_with_min_12() {
        assert_eq!(room_cap(0.0), ROOM_CAP);
        assert_eq!(room_cap(389.9), ROOM_CAP);
        assert_eq!(room_cap(390.0), 13);
        assert_eq!(room_cap(600.0), 20);
    }
}
