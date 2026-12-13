use crate::settings::Settings as St;

pub mod carriers;
pub mod flags;
pub mod pool;
pub mod souls;
mod shown;
#[cfg(test)]
mod sweep;

pub use souls::{is_item, of_item, KIND};

pub const SETTING: &str = "shuffle_enemy_souls";
pub const NUM: u16 = 607;
pub const START_SETTING: &str = "starting_enemy_souls";
pub const START_NUM: u16 = 609;
pub const MODE_SETTING: &str = "enemy_souls_mode";
pub const MODE_NUM: u16 = 613;
pub const MODE_ENEMIES: &str = "enemies";
pub const MODE_REGIONAL: &str = "regional";
pub const LOGIC: &str = "ootrr_enemy_souls";
pub const TIP: &str = "Each kind of enemy stays away until you find its soul, shuffled into the pool. Rooms that wait for a kill need the soul. If you get stuck, use Return with Navi to escape. Needs Return with Navi on.";
pub const START_TIP: &str = "Start the game with this many random enemy souls already owned. Those enemies appear right away and leave the shuffled pool. Untested in game.";
pub const MODE_TIP: &str = "Group enemy souls by enemy family (39 souls) or by dungeon and overworld region (32 souls). Untested in game.";
pub const NOTE: &str = "Enemy souls: each kind of enemy stays away until its soul is found, and the soul is shuffled into the pool.";
pub const REGIONAL_NOTE: &str = "Enemy souls (by region): enemies in each dungeon and overworld area stay away until that region's soul is found.";
pub const NEEDS_NAVI: &str = "shuffle_enemy_souls needs navi_return on, because Return with Navi is the way out of a room whose enemies have no soul yet";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Enemies,
    Regional,
}

impl Mode {
    pub fn on(self) -> bool {
        self != Mode::Off
    }

    pub fn regional(self) -> bool {
        self == Mode::Regional
    }

    pub fn souls(self) -> &'static [crate::boss_souls::Boss] {
        match self {
            Mode::Off => &[],
            Mode::Enemies => &souls::SOULS,
            Mode::Regional => &souls::REGIONS,
        }
    }

    pub fn logic_val(self) -> &'static str {
        match self {
            Mode::Off => "false",
            Mode::Enemies => "true",
            Mode::Regional => MODE_REGIONAL,
        }
    }
}

pub fn read(s: &St, navi: crate::qol::navi_return::Mode, bad: &mut Vec<String>) -> bool {
    let on: bool = crate::slice::support::toggle(s, SETTING, bad);
    if on && navi == crate::qol::navi_return::Mode::Off {
        bad.push(NEEDS_NAVI.to_string());
    }
    on
}

pub fn read_mode(s: &St, on: bool, bad: &mut Vec<String>) -> Mode {
    let raw: String = s.text(MODE_SETTING).map(str::to_string).unwrap_or_else(|e| {
        bad.push(e.to_string());
        MODE_ENEMIES.to_string()
    });
    if !on {
        return Mode::Off;
    }
    match raw.as_str() {
        MODE_ENEMIES => Mode::Enemies,
        MODE_REGIONAL => Mode::Regional,
        other => {
            bad.push(format!("{MODE_SETTING} has unknown value {other}"));
            Mode::Enemies
        }
    }
}

pub fn read_start(s: &St, mode: Mode, bad: &mut Vec<String>) -> usize {
    let n: i64 = s.int(START_SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        0
    });
    if !mode.on() {
        return 0;
    }
    let max: usize = souls::SOULS.len();
    if n < 0 || n as usize > max {
        bad.push(format!("{START_SETTING} must be between 0 and {max}, got {n}"));
        return 0;
    }
    (n as usize).min(mode.souls().len())
}

pub fn starting_souls(seed: &str, count: usize) -> Vec<&'static crate::boss_souls::Boss> {
    starting_souls_for(seed, Mode::Enemies, count)
}

pub fn starting_souls_for(seed: &str, mode: Mode, count: usize) -> Vec<&'static crate::boss_souls::Boss> {
    if count == 0 || !mode.on() {
        return Vec::new();
    }
    let mut all: Vec<&'static crate::boss_souls::Boss> = mode.souls().iter().collect();
    let mut rng: crate::rng::Rng = crate::rng::Rng::from_text(&format!("{seed}/starting_enemy_souls"));
    rng.shuffle(&mut all);
    all.truncate(count.min(all.len()));
    all.sort_by_key(|b| b.item);
    all
}

pub fn mode_of(over: &[(&str, &str)]) -> Mode {
    for (k, v) in over {
        if *k == LOGIC {
            return match *v {
                "true" => Mode::Enemies,
                MODE_REGIONAL => Mode::Regional,
                _ => Mode::Off,
            };
        }
    }
    Mode::Off
}

pub fn wanted(over: &[(&str, &str)]) -> bool {
    mode_of(over).on()
}

pub fn notes(on: bool) -> Vec<String> {
    notes_mode(if on { Mode::Enemies } else { Mode::Off })
}

pub fn notes_mode(mode: Mode) -> Vec<String> {
    match mode {
        Mode::Off => Vec::new(),
        Mode::Enemies => vec![NOTE.to_string()],
        Mode::Regional => vec![REGIONAL_NOTE.to_string()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value as Val;

    fn with(navi: &str) -> St {
        let mut s: St = St::default();
        s.set(SETTING, Val::Bool(true)).unwrap();
        s.set(crate::qol::NAVI, Val::s(navi)).unwrap();
        s
    }

    #[test]
    fn enemy_souls_is_off_by_default_and_the_default_string_is_unchanged() {
        let s: St = St::default();
        assert_eq!(s.flag(SETTING).unwrap(), false);
        assert_eq!(s.encode().unwrap(), "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B");
        assert_eq!(crate::settings::schema().get(SETTING).unwrap().num, NUM);
    }

    #[test]
    fn enemy_souls_string_round_trips_with_it_on() {
        let s: St = with("everywhere");
        let t: String = s.encode().unwrap();
        assert_ne!(t, St::default().encode().unwrap());
        let back: St = St::decode(&t).unwrap().settings;
        assert_eq!(back.flag(SETTING).unwrap(), true);
        assert_eq!(back.encode().unwrap(), t);
    }

    #[test]
    fn enemy_souls_is_refused_with_navi_off_and_accepted_with_dungeons_and_everywhere() {
        let mut bad: Vec<String> = Vec::new();
        assert!(read(&with("off"), crate::qol::navi_return::Mode::Off, &mut bad));
        assert_eq!(bad, vec![NEEDS_NAVI.to_string()]);
        assert!(crate::slice::support::plan(&with("off")).unwrap_err().to_string().contains(NEEDS_NAVI));
        for (id, m) in [("dungeons", crate::qol::navi_return::Mode::Dungeons), ("everywhere", crate::qol::navi_return::Mode::Everywhere)] {
            let mut bad: Vec<String> = Vec::new();
            assert!(read(&with(id), m, &mut bad), "{id}");
            assert!(bad.is_empty(), "{id}: {bad:?}");
            assert!(crate::slice::support::plan(&with(id)).unwrap().enemy_souls, "{id}");
        }
        let mut off: St = St::default();
        off.set(crate::qol::NAVI, Val::s("off")).unwrap();
        assert!(!crate::slice::support::plan(&off).unwrap().enemy_souls);
    }

    #[test]
    fn enemy_souls_is_greyed_out_without_navi_and_sits_on_the_dungeon_page() {
        let x: &crate::settings::Setting = crate::settings::schema().get(SETTING).unwrap();
        assert!(x.deps.iter().any(|d| d.on == crate::qol::NAVI && matches!(&d.cond, crate::settings::Cond::IsNot(_))));
        assert_eq!(crate::settings::menu::control(SETTING).map(|c| c.page.id), Some("dungeon"));
    }

    #[test]
    fn enemy_souls_number_is_unique_and_not_retired_and_the_tooltip_is_short() {
        assert_eq!(crate::settings::schema().settings.iter().filter(|x| x.num == NUM).count(), 1);
        assert!(crate::settings::list::retired_num(NUM).is_none());
        assert!(!crate::settings::list::retired_id(SETTING));
        assert!(!TIP.contains("Untested"));
        assert!(TIP.split_whitespace().count() < 50, "{}", TIP.split_whitespace().count());
        assert_eq!(crate::settings::schema().get(SETTING).unwrap().tip, TIP);
    }

    #[test]
    fn enemy_souls_wanted_and_notes_follow_the_setting() {
        assert!(wanted(&[(LOGIC, "true")]));
        assert!(!wanted(&[(LOGIC, "false")]) && !wanted(&[]));
        assert_eq!(notes(true), vec![NOTE.to_string()]);
        assert!(notes(false).is_empty());
    }

    #[test]
    fn starting_enemy_souls_is_zero_by_default_unique_and_deterministic() {
        let s: St = St::default();
        assert_eq!(s.int(START_SETTING).unwrap(), 0);
        assert_eq!(crate::settings::schema().get(START_SETTING).unwrap().num, START_NUM);
        assert_eq!(crate::settings::schema().settings.iter().filter(|x| x.num == START_NUM).count(), 1);
        assert!(crate::settings::list::retired_num(START_NUM).is_none());
        assert!(START_TIP.split_whitespace().count() < 50);
        let a: Vec<&'static crate::boss_souls::Boss> = starting_souls("seed-a", 5);
        let b: Vec<&'static crate::boss_souls::Boss> = starting_souls("seed-a", 5);
        assert_eq!(a.len(), 5);
        assert_eq!(a.iter().map(|x| x.item).collect::<Vec<_>>(), b.iter().map(|x| x.item).collect::<Vec<_>>());
        assert!(starting_souls("seed-a", 0).is_empty());
        assert_eq!(starting_souls("seed-a", 99).len(), souls::SOULS.len());
    }
}
