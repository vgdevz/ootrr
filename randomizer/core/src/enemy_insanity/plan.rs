use crate::settings::Settings;
use crate::slice::support::Mode;

pub const SETTING: &str = "shuffle_enemy_items";
pub const NUM: u16 = 608;
pub const TIP: &str = "Enemies hold shuffled items. Untested in game.";

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Mode {
    crate::pot_slice::plan::mode_of(s, SETTING, bad)
}

pub fn notes(m: Mode) -> Vec<String> {
    if m == Mode::Off {
        return Vec::new();
    }
    vec!["Enemies hold shuffled items. Experimental and untested in the game.".to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;

    #[test]
    fn the_setting_reads_every_choice_and_defaults_off() {
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&Settings::default(), &mut bad), Mode::Off);
        for (v, m) in [("off", Mode::Off), ("overworld", Mode::Overworld), ("dungeons", Mode::Dungeons), ("all", Mode::All)] {
            let mut t: Settings = Settings::default();
            t.set(SETTING, Value::s(v)).unwrap();
            assert_eq!(read(&t, &mut bad), m);
        }
        assert!(bad.is_empty());
        assert!(notes(Mode::Off).is_empty());
        assert_eq!(notes(Mode::All).len(), 1);
    }

    const DEFAULT_STRING: &str = "OOTRR1-EYAQCJYBAEZQCAKOAEBGSAIAQ4AQCAH2AEAQB35B";

    #[test]
    fn the_settings_string_round_trips_each_choice_and_the_default_string_is_unchanged() {
        assert_eq!(Settings::default().encode().unwrap(), DEFAULT_STRING);
        let mut off: Settings = Settings::default();
        off.set(SETTING, Value::s("off")).unwrap();
        assert_eq!(off.encode().unwrap(), DEFAULT_STRING);
        let mut seen: Vec<String> = vec![DEFAULT_STRING.to_string()];
        for v in ["overworld", "dungeons", "all"] {
            let mut t: Settings = Settings::default();
            t.set(SETTING, Value::s(v)).unwrap();
            let text: String = t.encode().unwrap();
            assert!(!seen.contains(&text), "{v}");
            let l: crate::settings::Loaded = Settings::decode(&text).unwrap();
            assert!(l.warnings.is_empty(), "{:?}", l.warnings);
            assert_eq!(l.settings.text(SETTING).unwrap(), v);
            seen.push(text);
        }
        let l: crate::settings::Loaded = Settings::decode(DEFAULT_STRING).unwrap();
        assert_eq!(l.settings.text(SETTING).unwrap(), "off");
    }

    #[test]
    fn the_number_is_a_fork_number_used_once() {
        assert!(NUM >= 600);
        let sc: crate::settings::model::Schema = crate::settings::list::build();
        let n: usize = sc.settings.iter().filter(|s| s.num == NUM).count();
        assert_eq!(n, 1);
        let t: &str = sc.settings.iter().find(|s| s.id == SETTING).map(|s| s.tip.as_str()).unwrap_or("");
        assert_eq!(t, TIP);
    }
}
