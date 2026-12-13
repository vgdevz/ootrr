use crate::settings::Settings;

pub mod carrier;
pub mod chest;
pub mod door;
pub mod ganon_door;
pub mod logic;
pub mod pool;
pub mod room;
pub mod seeds;
pub mod tbox;
#[cfg(test)]
pub mod verify;

pub const SETTING: &str = "shuffle_boss_souls";
pub const NUM: u16 = 605;
pub const GANON_SETTING: &str = "shuffle_ganon_soul";
pub const GANON_NUM: u16 = 606;
pub const GANON_FLAG: &str = "Ootrr_BossSoul_Ganon";
pub const KIND: &str = "BossSoul";
pub const TIP: &str = "Each dungeon boss stays away until you find its soul. If you get stuck in an empty boss room, use Return with Navi to escape. Needs Return with Navi on. Ganondorf's soul is its own setting.";
pub const GANON_TIP: &str = "Ganondorf stays away until you find his soul, shuffled into the pool. Navi names it with the other things his boss door wants. Works with or without the dungeon boss souls.";
pub const NOTE: &str = "Boss souls: Queen Gohma, King Dodongo, Barinade, Phantom Ganon, Volvagia, Morpha, Bongo Bongo and Twinrova each have a soul item, shuffled into the pool in place of junk items. A soul sets its saved flag where it is found and names the boss. Each boss room creates its boss only when that flag is set, and its intro and door trap only then. The logic wants the soul for every boss. Souls are never put in pots, crates, rocks, grass or beehives, where they could be lost.";
pub const GANON_NOTE: &str = "Ganondorf's soul: his boss door at the top of the tower opens only with his soul, and Navi names it among the things the door still wants. Behind the door, his room creates him and locks its stairs door only with the soul, and the door runs his intro only with it. The logic wants the soul for Ganon.";
pub const NEEDS_NAVI: &str = "shuffle_boss_souls needs navi_return on, because Return with Navi is the way out of a boss room whose boss has no soul yet";
pub const CHOICES: [(&str, &str, &str); 2] = [
    ("off", "Off", "Every dungeon boss is there as usual."),
    ("dungeons", "Dungeon bosses", "The eight dungeon bosses each need their soul."),
];

/// Which souls a seed has. The dungeon bosses' souls (shuffle_boss_souls) and Ganondorf's
/// (shuffle_ganon_soul) are two settings, so Ganon's can go without the dungeon bosses'.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Default)]
pub enum Mode {
    #[default]
    Off,
    Dungeons,
    Ganon,
    All,
}

pub const MODES: [Mode; 4] = [Mode::Off, Mode::Dungeons, Mode::Ganon, Mode::All];

impl Mode {
    pub fn on(self) -> bool {
        self != Mode::Off
    }

    pub fn dungeons(self) -> bool {
        matches!(self, Mode::Dungeons | Mode::All)
    }

    pub fn ganon(self) -> bool {
        matches!(self, Mode::Ganon | Mode::All)
    }

    pub fn from_parts(dungeons: bool, ganon: bool) -> Mode {
        match (dungeons, ganon) {
            (false, false) => Mode::Off,
            (true, false) => Mode::Dungeons,
            (false, true) => Mode::Ganon,
            (true, true) => Mode::All,
        }
    }

    /// The logic key value; the settings hold the two parts (see [`set`]).
    pub fn id(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Dungeons => "dungeons",
            Mode::Ganon => "ganon",
            Mode::All => "all",
        }
    }

    pub fn of(id: &str) -> Option<Mode> {
        MODES.into_iter().find(|m| m.id() == id)
    }

    pub fn bosses(self) -> &'static [Boss] {
        match self {
            Mode::Off => &BOSSES[..0],
            Mode::Dungeons => &BOSSES[..DUNGEON_BOSSES],
            Mode::Ganon => &BOSSES[DUNGEON_BOSSES..],
            Mode::All => &BOSSES[..],
        }
    }
}

/// Writes a mode into its two settings.
pub fn set(s: &mut Settings, m: Mode) -> crate::error::Res<()> {
    s.set(SETTING, crate::settings::Value::s(if m.dungeons() { "dungeons" } else { "off" }))?;
    s.set(GANON_SETTING, crate::settings::Value::Bool(m.ganon()))?;
    Ok(())
}

pub const DUNGEON_BOSSES: usize = 8;
pub const EVENTS: &str = "events";
pub const LOCATIONS: &str = "locations";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Gate {
    Need,
    Lacks,
}

pub const POSES: &str = "EnemyDictionary";

#[derive(Debug, PartialEq)]
pub struct Boss {
    pub tag: &'static str,
    pub name: &'static str,
    pub item: &'static str,
    pub event: &'static str,
    pub table: &'static str,
    pub flag: &'static str,
    pub text: &'static str,
    pub module: &'static str,
    pub call: &'static str,
    pub gates: &'static [(&'static str, Gate)],
    pub dict: &'static str,
    pub poses: &'static str,
    pub below: f32,
}

pub const BOSSES: [Boss; 9] = [
    Boss {
        tag: "Gohma",
        name: "Queen Gohma",
        item: "Queen Gohma Soul",
        event: "Defeat Queen Gohma",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Gohma",
        text: "You found the soul of Queen Gohma. She can now be fought deep inside the Deku Tree.",
        module: "Logic/InsideTheDekuTree_Level_Room_L_Common_865f.logic.module.ainb",
        call: "Enemy_DungeonBoss_Gohma_Prefab_b75b.logic.module",
        gates: &[("Delete_Gohma", Gate::Lacks), ("Request_Trap", Gate::Need), ("Delete_EventRequestActor_Trap", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_Gohma_Dictionary",
        poses: POSES,
        below: 0.206,
    },
    Boss {
        tag: "Dodongo",
        name: "King Dodongo",
        item: "King Dodongo Soul",
        event: "Defeat King Dodongo",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Dodongo",
        text: "You found the soul of King Dodongo. He can now be fought in Dodongo's Cavern.",
        module: "Logic/Gimmick_DodongoCavern_BossBattle_75a7.logic.module.ainb",
        call: "Enemy_DungeonBoss_Dodongo_Set_c635.logic.module",
        gates: &[("Generate_Boss", Gate::Need), ("Delete_EventRequestActor", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_Dodongo_Dictionary",
        poses: POSES,
        below: 0.0,
    },
    Boss {
        tag: "Barinade",
        name: "Barinade",
        item: "Barinade Soul",
        event: "Defeat Barinade",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Barinade",
        text: "You found the soul of Barinade. It can now be fought in Jabu-Jabu's Belly.",
        module: "Logic/InsideJabuJabuBelly_Level_Room_15_Prefab_39e3.logic.module.ainb",
        call: "Enemy_DungeonBoss_Barinade_Prefab_f176.logic.module",
        gates: &[("Create_Barinade", Gate::Need), ("Lock_Door", Gate::Need)],
        dict: "Enemy_DungeonBoss_Barinade_Dictionary",
        poses: "Enemy_DungeonBoss_Barinade_Animation",
        below: 0.0,
    },
    Boss {
        tag: "Phantom",
        name: "Phantom Ganon",
        item: "Phantom Ganon Soul",
        event: "Defeat Phantom Ganon",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Phantom",
        text: "You found the soul of Phantom Ganon. He can now be fought in the Forest Temple.",
        module: "Logic/ForestTemple_Level_Room_22_Prefab_c724.logic.module.ainb",
        call: "EnemyDungeonBossPhantomGanondorf_0ece.logic.module",
        gates: &[("Create_Phantom", Gate::Need), ("Create_Trap", Gate::Need), ("Delete_EventRequestActor", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_PhantomGanon_Dictionary",
        poses: POSES,
        below: 0.219,
    },
    Boss {
        tag: "Volvagia",
        name: "Volvagia",
        item: "Volvagia Soul",
        event: "Defeat Volvagia",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Volvagia",
        text: "You found the soul of Volvagia. It can now be fought in the Fire Temple.",
        module: "Logic/FireTemple_Level_Room_26_Prefab_80f5.logic.module.ainb",
        call: "Enemy_DungeonBoss_Volvagia_Main_e0cf.logic.module",
        gates: &[("Create_Boss", Gate::Need), ("Delete_EventRequestActor", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_Volvagia_Dictionary",
        poses: POSES,
        below: 0.0,
    },
    Boss {
        tag: "Morpha",
        name: "Morpha",
        item: "Morpha Soul",
        event: "Defeat Morpha",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Morpha",
        text: "You found the soul of Morpha. It can now be fought in the Water Temple.",
        module: "Logic/WaterTemple_Level_Room_23_Prefab_eb85.logic.module.ainb",
        call: "Enemy_DungeonBoss_Morpha_Prefab_870e.logic.module",
        gates: &[("Create_Morpha", Gate::Need), ("CloseShutter", Gate::Need), ("Delete_EventRequestActor", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_Morpha_Dictionary",
        poses: POSES,
        below: 0.0,
    },
    Boss {
        tag: "Bongo",
        name: "Bongo Bongo",
        item: "Bongo Bongo Soul",
        event: "Defeat Bongo Bongo",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Bongo",
        text: "You found the soul of Bongo Bongo. It can now be fought in the Shadow Temple.",
        module: "Logic/ShadowTemple_Level_Room_B3FB4F_Q_Prefab_f38f.logic.module.ainb",
        call: "Enemy_DungeonBoss_BongoBongo_Prefab_c62d.logic.module",
        gates: &[("Cerate_Boss", Gate::Need), ("Delete_EventRequestActor", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_BongoBongo_Dictionary",
        poses: POSES,
        below: 0.122,
    },
    Boss {
        tag: "Twinrova",
        name: "Twinrova",
        item: "Twinrova Soul",
        event: "Defeat Twinrova",
        table: EVENTS,
        flag: "Ootrr_BossSoul_Twinrova",
        text: "You found the soul of Twinrova. The sisters can now be fought in the Spirit Temple.",
        module: "Logic/SpiritTemple_Level_Room_34_Prefab_90de.logic.module.ainb",
        call: "Enemy_DungeonBoss_Twinrova_Prefab_6165.logic.module",
        gates: &[("Cerate_Boss_00", Gate::Need), ("Cerate_Boss_01", Gate::Need), ("Delete_EventRequestActor_BossAppear", Gate::Lacks)],
        dict: "Enemy_DungeonBoss_Twinrova_Dictionary",
        poses: POSES,
        below: 0.407,
    },
    Boss {
        tag: "Ganon",
        name: "Ganondorf",
        item: "Ganondorf Soul",
        event: "Ganon",
        table: LOCATIONS,
        flag: GANON_FLAG,
        text: "You found the soul of Ganondorf. He can now be fought at the top of Ganon's Tower.",
        module: "Logic/InsideGanonCastle_Level_Room_26_Prefab_48f0.logic.module.ainb",
        call: "Enemy_DungeonBoss_Ganondorf_Prefab_f52a.logic.module",
        gates: &[("Create_Ganondorf", Gate::Need), ("LockDoor_DownStairs", Gate::Need)],
        dict: "Enemy_DungeonBoss_Ganondorf_Dictionary",
        poses: POSES,
        below: 0.242,
    },
];

pub fn mode(s: &Settings, navi: crate::qol::navi_return::Mode, bad: &mut Vec<String>) -> Mode {
    let dungeons: bool = match s.text(SETTING) {
        Ok("off") => false,
        Ok("dungeons") => true,
        Ok(v) => {
            bad.push(format!("{SETTING} is {v}, which is not a known choice"));
            false
        }
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    };
    let ganon: bool = s.flag(GANON_SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    let m: Mode = Mode::from_parts(dungeons, ganon);
    if m.dungeons() && navi == crate::qol::navi_return::Mode::Off {
        bad.push(NEEDS_NAVI.to_string());
    }
    m
}

pub fn all() -> impl Iterator<Item = &'static Boss> {
    BOSSES.iter().chain(crate::enemy_souls::souls::all())
}

pub fn of_item(item: &str) -> Option<&'static Boss> {
    all().find(|b| b.item == item)
}

pub fn of_tag(tag: &str) -> Option<&'static Boss> {
    all().find(|b| b.tag == tag)
}

impl Boss {
    pub fn shown(&self) -> String {
        format!("{} Soul", self.name)
    }
}

pub fn is_item(item: &str) -> bool {
    of_item(item).is_some()
}

pub fn flags(m: Mode) -> Vec<String> {
    m.bosses().iter().map(|b| b.flag.to_string()).collect()
}

pub fn active(m: Mode, item: &str) -> bool {
    m.bosses().iter().any(|b| b.item == item)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;

    use super::*;
    use crate::settings::Value;
    use crate::slice::data::Data;
    use crate::slice::support::plan;

    fn with(m: Mode) -> Settings {
        let mut s: Settings = Settings::default();
        set(&mut s, m).unwrap();
        s
    }

    #[test]
    fn the_table_names_nine_bosses_with_their_own_items_flags_and_rooms() {
        let d: Data = Data::load().unwrap();
        let mut seen: BS<&str> = BS::new();
        for b in &BOSSES {
            assert!(d.item(b.item).is_some_and(|i| i.kind == KIND && i.adv && i.actor.is_none() && i.dungeon.is_none()), "{}", b.item);
            assert!(b.item.starts_with(b.name), "{}", b.tag);
            assert_eq!(b.shown(), b.item, "{}", b.tag);
            assert!(b.table == LOCATIONS || b.event == format!("Defeat {}", b.name), "{}", b.tag);
            assert!(b.flag.len() <= crate::ap::saved::MAX_NAME && b.flag == format!("Ootrr_BossSoul_{}", b.tag), "{}", b.flag);
            for k in [b.tag, b.item, b.flag, b.module, b.call] {
                assert!(seen.insert(k), "{k}");
            }
            assert!(!b.gates.is_empty() && b.gates.iter().any(|g| g.1 == Gate::Need || g.0.starts_with("Delete_") && g.0 != "Delete_EventRequestActor"), "{}", b.tag);
            assert!(b.text.split_whitespace().count() <= 20 && b.text.contains(b.name), "{}", b.text);
            assert!(crate::pickup_pack::is_actor_name(&format!("Obj_Soul_{}", b.tag)), "{}", b.tag);
        }
        assert_eq!(d.items.iter().filter(|i| i.kind == KIND).count(), BOSSES.len());
        assert_eq!(Mode::Dungeons.bosses().len(), 8);
        assert!(Mode::Dungeons.bosses().iter().all(|b| b.table == EVENTS));
        assert_eq!(Mode::All.bosses().len(), 9);
        assert_eq!(Mode::All.bosses()[8].tag, "Ganon");
        assert_eq!(Mode::Ganon.bosses().iter().map(|b| b.tag).collect::<Vec<&str>>(), vec!["Ganon"]);
        assert_eq!(Mode::Ganon.bosses()[0].flag, GANON_FLAG);
        assert!(Mode::Off.bosses().is_empty());
        for m in MODES {
            assert_eq!(Mode::from_parts(m.dungeons(), m.ganon()), m);
            assert_eq!(Mode::of(m.id()), Some(m));
            assert_eq!(m.bosses().len(), usize::from(m.dungeons()) * 8 + usize::from(m.ganon()));
        }
        assert!(active(Mode::Ganon, "Ganondorf Soul") && !active(Mode::Ganon, "Morpha Soul"));
        assert!(active(Mode::All, "Ganondorf Soul") && !active(Mode::Dungeons, "Ganondorf Soul") && active(Mode::Dungeons, "Morpha Soul"));
        assert_eq!(flags(Mode::Dungeons).len(), 8);
        assert_eq!(flags(Mode::All).len(), 9);
    }

    #[test]
    fn the_setting_is_off_by_default_and_keeps_the_default_string() {
        assert_eq!(plan(&Settings::default()).unwrap().souls, Mode::Off);
        assert_eq!(plan(&with(Mode::Dungeons)).unwrap().souls, Mode::Dungeons);
        assert_eq!(plan(&with(Mode::All)).unwrap().souls, Mode::All);
        assert_eq!(plan(&with(Mode::Ganon)).unwrap().souls, Mode::Ganon);
        assert_eq!(with(Mode::Ganon).text(SETTING).unwrap(), "off");
        assert_eq!(Settings::default().encode().unwrap(), with(Mode::Off).encode().unwrap());
        assert_ne!(Settings::default().encode().unwrap(), with(Mode::Dungeons).encode().unwrap());
        assert_ne!(with(Mode::All).encode().unwrap(), with(Mode::Dungeons).encode().unwrap());
        assert_ne!(with(Mode::Ganon).encode().unwrap(), with(Mode::Off).encode().unwrap());
        let notes = |m: Mode| -> Vec<String> { plan(&with(m)).unwrap().notes };
        assert!(notes(Mode::Dungeons).iter().any(|n| n == NOTE) && !notes(Mode::Dungeons).iter().any(|n| n == GANON_NOTE));
        assert!(notes(Mode::All).iter().any(|n| n == NOTE) && notes(Mode::All).iter().any(|n| n == GANON_NOTE));
        assert!(!notes(Mode::Off).iter().any(|n| n == NOTE || n == GANON_NOTE));
        assert!(!notes(Mode::Ganon).iter().any(|n| n == NOTE) && notes(Mode::Ganon).iter().any(|n| n == GANON_NOTE));
        let mut s: Settings = with(Mode::Dungeons);
        s.set("shuffle_chests", Value::s("off")).unwrap();
        assert_eq!(plan(&s).unwrap().souls, Mode::Dungeons, "chests off no longer refuses the souls");
        let mut s: Settings = with(Mode::All);
        s.set(crate::qol::NAVI, Value::s("off")).unwrap();
        assert!(plan(&s).unwrap_err().to_string().contains(NEEDS_NAVI));
        let mut s: Settings = with(Mode::Ganon);
        s.set(crate::qol::NAVI, Value::s("off")).unwrap();
        assert_eq!(plan(&s).unwrap().souls, Mode::Ganon, "Ganon's room keeps its stairs open, so his soul alone needs no Navi");
        let mut s: Settings = with(Mode::Dungeons);
        s.set(crate::qol::NAVI, Value::s("dungeons")).unwrap();
        assert_eq!(plan(&s).unwrap().souls, Mode::Dungeons);
    }

    #[test]
    fn the_web_page_greys_the_setting_out_without_navi_only() {
        assert!(with(Mode::Dungeons).is_enabled(SETTING));
        let mut s: Settings = with(Mode::All);
        s.set(crate::qol::NAVI, Value::s("off")).unwrap();
        assert!(!s.is_enabled(SETTING));
        assert!(s.is_enabled(GANON_SETTING));
        let mut s: Settings = with(Mode::Dungeons);
        s.set("shuffle_chests", Value::s("off")).unwrap();
        assert!(s.is_enabled(SETTING));
        let mut s: Settings = with(Mode::Dungeons);
        s.set(crate::qol::NAVI, Value::s("dungeons")).unwrap();
        assert!(s.is_enabled(SETTING));
    }

    #[test]
    fn the_settings_string_round_trips_with_each_choice() {
        for m in MODES {
            let s: Settings = with(m);
            let t: String = s.encode().unwrap();
            let back: Settings = Settings::decode(&t).unwrap().settings;
            assert_eq!(plan(&back).unwrap().souls, m);
            assert_eq!(back.encode().unwrap(), t);
        }
        let sch: &crate::settings::Schema = crate::settings::schema();
        let me: &crate::settings::Setting = sch.settings.iter().find(|x| x.id == SETTING).unwrap();
        let ids: Vec<&str> = me.choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, CHOICES.iter().map(|c| c.0).collect::<Vec<&str>>());
        assert!(CHOICES.iter().all(|c| Mode::of(c.0).is_some_and(|m| !m.ganon())));
    }

    #[test]
    fn the_setting_number_is_a_fork_number_and_unique() {
        let sch: &crate::settings::Schema = crate::settings::schema();
        for (id, num) in [(SETTING, NUM), (GANON_SETTING, GANON_NUM)] {
            let mine: Vec<&crate::settings::Setting> = sch.settings.iter().filter(|x| x.id == id).collect();
            assert_eq!(mine.len(), 1, "{id}");
            assert_eq!(mine[0].num, num);
            assert!(num >= 600, "fork-only settings take numbers from 600 up");
            assert!(crate::settings::list::retired_num(num).is_none());
        }
        let nums: BS<u16> = sch.settings.iter().map(|x| x.num).collect();
        assert_eq!(nums.len(), sch.settings.len(), "two settings share a number");
    }

    #[test]
    fn the_tooltips_are_short() {
        assert!(TIP.split_whitespace().count() <= 50, "{}", TIP.split_whitespace().count());
        assert!(GANON_TIP.split_whitespace().count() <= 50, "{}", GANON_TIP.split_whitespace().count());
        assert!(CHOICES.iter().all(|c| c.2.split_whitespace().count() <= 20));
    }
}
