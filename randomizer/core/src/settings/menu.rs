
use std::collections::BTreeSet as Set;

use super::model::Schema;
use crate::json::Json;

pub struct Section {
    pub label: &'static str,
    pub ids: &'static [&'static str],
}

pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub heading: &'static str,
    pub sections: &'static [Section],
}

const fn sec(label: &'static str, ids: &'static [&'static str]) -> Section {
    Section { label, ids }
}

pub enum Widget {
    Check,
    Pick(&'static [&'static str], usize),
    Slider(i64, i64, i64),
}

pub enum Entry {
    Stub(&'static str, Widget, &'static str),
    View(&'static View),
    Plain(&'static str),
    Hidden(&'static str),
    Each(&'static str),
}

pub struct View {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub kind: Kind,
    pub opts: &'static [Opt],
}

pub enum Kind {
    Pick,
    Check,
    Steps(i64, i64),
    Number(i64, i64, bool, &'static str),
}

pub struct Opt {
    pub label: &'static str,
    pub ours: &'static str,
    pub live: bool,
    pub needs: &'static str,
    pub also: &'static str,
}

const fn yes(label: &'static str, ours: &'static str) -> Opt {
    Opt { label, ours, live: true, needs: "", also: "" }
}

const fn needs(label: &'static str, ours: &'static str, on: &'static str) -> Opt {
    Opt { label, ours, live: true, needs: on, also: "" }
}

const fn broken(label: &'static str, ours: &'static str) -> Opt {
    Opt { label, ours, live: false, needs: "", also: "" }
}

const fn also(label: &'static str, ours: &'static str, also: &'static str) -> Opt {
    Opt { label, ours, live: true, needs: "", also }
}

const fn missing(label: &'static str) -> Opt {
    Opt { label, ours: "", live: false, needs: "", also: "" }
}

const fn gray_check(label: &'static str, tip: &'static str) -> Entry {
    Entry::Stub(label, Widget::Check, tip)
}

const fn gray_pick(label: &'static str, opts: &'static [&'static str], at: usize, tip: &'static str) -> Entry {
    Entry::Stub(label, Widget::Pick(opts, at), tip)
}




const NO_LOGIC: View = View {
    id: "logic_rules",
    label: "No Logic",
    tip: "Items are placed with no logic check. The seed may be impossible to beat.",
    kind: Kind::Check,
    opts: &[yes("Off", "glitchless"), yes("On", "no_logic")],
};

const STARTING_AGE: View = View {
    id: "starting_age",
    label: "Starting Age",
    tip: "Child - Start as a child in Kokiri Forest.\n\nAdult - Start as an adult in the Temple of Time with the Master Sword. Rauru's reward is yours from the start.\n\nRandom - The seed picks child or adult.\n\nOn an adult start, Closed - Classic needs the three Spiritual Stones and the Song of Time when Dungeon Rewards are shuffled. Otherwise the closed choices need only the Song of Time. Play it at the altar, then use the Master Sword pedestal to become a child. You start with the Song of Time and an Ocarina when they are not shuffled. Adult cannot be used with Closed - Vanilla. Random can. On an adult start, Kokiri Forest is open. With Master Sword Shuffle on, an adult start has no sword until you find it. Untested in game.",
    kind: Kind::Pick,
    opts: &[yes("Child", "child"), needs("Adult", "adult", "door_of_time_condition!=vanilla"), yes("Random", "random")],
};

const BIG_POE: View = View {
    id: "big_poe_one",
    label: "Big Poe Target Count",
    tip: "How many Big Poes the Poe collector wants.",
    kind: Kind::Steps(1, 5),
    opts: &[yes("1", "true"), yes("5", "false")],
};

const PLANT_BEANS: View = View {
    id: "plant_beans",
    label: "Skip Planting Beans",
    tip: "Every bean patch starts planted, so the adult bean platforms are there from the start. The Magic Bean is taken out of the item pool.",
    kind: Kind::Check,
    opts: &[yes("Off", "false"), yes("On", "true")],
};

const EPONA: View = View {
    id: "skip_epona_race",
    label: "Skip Epona Race",
    tip: "Epona's Song is enough to call Epona. No race against Ingo.",
    kind: Kind::Check,
    opts: &[yes("Don't Skip", "false"), yes("Skip", "true")],
};

const RAINBOW_BRIDGE: View = View {
    id: "bridge",
    label: "Rainbow Bridge",
    tip: RAINBOW_BRIDGE_TIP,
    kind: Kind::Pick,
    opts: &[
        yes("Vanilla", "vanilla"),
        yes("Always open", "open"),
        broken("Stones", "stones"),
        yes("Medallions", "medallions"),
        yes("Dungeon rewards", "dungeons"),
        missing("Dungeons"),
        broken("Tokens", "tokens"),
        needs("Triforce Pieces", "triforce", "triforce_hunt"),
    ],
};

const GANON_BK: View = View {
    id: "shuffle_ganon_bosskey",
    label: "Ganon's Boss Key",
    tip: "Where Ganon's Boss Key is.\n\nVanilla - Its usual spot.\n\nOwn dungeon - Anywhere in Ganon's Castle.\n\nStart with - You start with it.\n\nAny dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.\n\nTrigger - Given once you have the set number of Stones, Medallions, rewards, cleared dungeons, Skulltula tokens or Triforce Pieces.\n\nLACS - Dungeon Rewards - Zelda gives it in the Light Arrows Cutscene once you hold the set number of Stones and Medallions.\n\nLACS - Medallions - The same, counting only Medallions.\n\nSame Region - In Ganon's Castle or an area near it.",
    kind: Kind::Pick,
    opts: &[
        yes("Vanilla", "vanilla"),
        yes("Own Dungeon", "dungeon"),
        yes("Start With", "remove"),
        yes("Any Dungeon", "any_dungeon"),
        yes("Overworld", "overworld"),
        yes("Anywhere", "keysanity"),
        yes("LACS - Dungeon Rewards", "lacs_dungeons"),
        yes("LACS - Medallions", "lacs_medallions"),
        needs("LACS - Triforce Pieces", "lacs_triforce", "triforce_hunt"),
        broken("Trigger-Stones", "stones"),
        broken("Trigger-Medallions", "medallions"),
        broken("Trigger-Rewards", "dungeons"),
        missing("Trigger-Dungeons"),
        broken("Trigger-Tokens", "tokens"),
        missing("Trigger-Triforce Pieces"),
        yes("Same Region", "regional"),
    ],
};

const FOREST: View = View {
    id: "open_forest",
    label: "Kokiri Forest",
    tip: "Open - The forest exit and the Deku Tree are open.\n\nClosed - They open with the story.\n\nSkip Zelda Meeting needs Open.\n\nOn an adult start, Kokiri Forest is open. Untested in game.",
    kind: Kind::Pick,
    // Skip Zelda Meeting needs the forest open (settings/list.rs), so the closed choice locks out.
    opts: &[yes("Open", "open"), needs("Closed", "closed", "!skip_child_zelda")],
};

const GV_BRIDGE: View = View {
    id: "gerudo_bridge_open",
    label: "Gerudo Valley Bridge",
    tip: "Vanilla - The Gerudo Valley bridge is broken until the carpenters are rescued.\n\nRepaired - The bridge is fixed from the start.",
    kind: Kind::Pick,
    opts: &[yes("Vanilla", "false"), yes("Repaired", "true")],
};

const DOOR_OF_TIME: View = View {
    id: "door_of_time_condition",
    label: "Door of Time",
    tip: "What opens the Door of Time. For the Closed choices, play the Song of Time at the altar once you meet the requirement.\n\nClosed - Vanilla - Clear Dodongo's Cavern and Jabu-Jabu's Belly.\n\nClosed - Classic - Hold all three Spiritual Stones.\n\nClosed - Song Only - Just play the Song of Time.\n\nOpen - The door is already open.\n\nOn an adult start, Closed - Classic needs the three Spiritual Stones when Dungeon Rewards are shuffled. Otherwise the closed choices need only the Song of Time. Closed - Vanilla cannot be used with Starting Age Adult. Untested in game.",
    kind: Kind::Pick,
    opts: &[
        needs("Closed - Vanilla", "vanilla", "starting_age!=adult"),
        needs("Closed - Classic", "stones", "starting_age!=adult|shuffle_dungeon_rewards!=vanilla"),
        yes("Closed - Song Only", "song"),
        yes("Open", "open"),
    ],
};

const ZORAS_FOUNTAIN: View = View {
    id: "zora_fountain",
    label: "Zora's Fountain",
    tip: "Closed - Show Ruto's Letter to King Zora as a child to move him.\n\nClosed as child - Only the child needs the letter. As an adult he has already moved.\n\nOpen - King Zora has already moved. Ruto's Letter is replaced by an empty Bottle.",
    kind: Kind::Pick,
    opts: &[yes("Closed", "closed"), broken("Closed as child", "adult"), yes("Open", "open")],
};

const JABU: View = View {
    id: "jabu_open",
    label: "Jabu-Jabu",
    tip: "Closed - Jabu-Jabu needs a fish.\n\nOpen - Jabu-Jabu's mouth is already open.",
    kind: Kind::Pick,
    opts: &[yes("Closed", "false"), yes("Open", "true")],
};

const CARPENTERS: View = View {
    id: "gerudo_fortress",
    label: "Fortress Carpenters",
    tip: "How many carpenters you rescue in Gerudo Fortress.\n\nNormal - All four.\n\nFast - Just one. The last rescue gives the Membership Card check.\n\nOpen - None. You start with the Membership Card, and its check is at the first jail cell.\n\nGerudo Fortress Keyrings need Normal.",
    kind: Kind::Pick,
    opts: &[
        yes("Normal", "normal"),
        yes("Fast", "fast"),
        yes("Open", "open"),
    ],
};

const TRIALS: View = View {
    id: "skip_ganon_trials",
    label: "Ganon's Trials",
    tip: "Skip - No trials.\n\nSet Number - Clear the set number of trials, any of the six.\n\nRandom - The seed picks a number from 0 to 6. The seed's report shows it.",
    kind: Kind::Pick,
    opts: &[also("Skip", "true", "trials_random=false"), also("Set Number", "false", "trials_random=false"), also("Random", "false", "trials_random=true")],
};

const TRIAL_COUNT: View = View {
    id: "trials",
    label: "Ganon's Trials Count",
    tip: "How many of Ganon's six trials you need to clear.",
    kind: Kind::Number(0, 6, true, "!trials_random"),
    opts: &[],
};

const DUNGEON_ENTRANCES: View = View {
    id: "shuffle_entrances",
    label: "Shuffle Dungeon Entrances",
    tip: "Shuffle the dungeon entrances, including Bottom of the Well, Ice Cavern and Gerudo Training Ground. Ganon's Castle has its own option. Some dungeons also open to both ages.",
    kind: Kind::Pick,
    opts: &[yes("Off", "off"), yes("On", "dungeons"), missing("On + Ganon")],
};

const WIN_CONDITION_PICK: View = View {
    id: "triforce_hunt",
    label: "Win Condition",
    tip: "What finishes the game.\n\nDefeat Ganon - Beat Ganon, as usual.\n\nTriforce Hunt - Collect the needed Triforce Pieces.\n\nTriforce Hunt, then Ganon - The last needed piece gives Ganon's Boss Key, and you win by beating Ganon.\n\nThe other choices aren't available yet.",
    kind: Kind::Pick,
    opts: &[
        also("Defeat Ganon", "false", "triforce_hunt_ganon=false"),
        also("Triforce Hunt", "true", "triforce_hunt_ganon=false"),
        also("Triforce Hunt, then Ganon", "true", "triforce_hunt_ganon=true"),
        missing("Anywhere"),
        missing("Trigger-Stones"),
        missing("Trigger-Medallions"),
        missing("Trigger-Rewards"),
        missing("Trigger-Dungeons"),
        missing("Trigger-Tokens"),
    ],
};

const RAINBOW_BRIDGE_TIP: &str = "What opens the Rainbow Bridge to Ganon's Castle.\n\nVanilla - Defeat Bongo Bongo and Twinrova.\n\nAlways open - Nothing. The bridge appears when you walk up to it as an adult.\n\nStones - The set number of Spiritual Stones.\n\nMedallions - The set number of Medallions.\n\nDungeon rewards - The set number of Stones and Medallions together.\n\nDungeons - The set number of cleared dungeons (step into the blue warp).\n\nTokens - The set number of Skulltula tokens.";


const MAPS: View = View {
    id: "shuffle_mapcompass",
    label: "Maps/Compasses",
    tip: "Start with - You start with all of them.\n\nVanilla - Their usual spots.\n\nOwn dungeon - Inside their own dungeon.\n\nAny dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.\n\nSame Region - In their dungeon or a nearby area.",
    kind: Kind::Pick,
    opts: &[
        yes("Start With", "startwith"),
        yes("Vanilla", "vanilla"),
        yes("Own Dungeon", "dungeon"),
        yes("Any Dungeon", "any_dungeon"),
        broken("Overworld", "overworld"),
        yes("Anywhere", "keysanity"),
        yes("Same Region", "regional"),
    ],
};

const SMALL_KEYS: View = View {
    id: "shuffle_smallkeys",
    label: "Small Key Shuffle",
    tip: "Start with - You start with all of them.\n\nVanilla - Their usual spots.\n\nOwn dungeon - Inside their own dungeon.\n\nAny dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.\n\nKeys found outside their own dungeon are coloured by dungeon.",
    kind: Kind::Pick,
    opts: &[
        missing("Start With"),
        yes("Vanilla", "vanilla"),
        yes("Own Dungeon", "dungeon"),
        yes("Any Dungeon", "any_dungeon"),
        broken("Overworld", "overworld"),
        yes("Anywhere", "keysanity"),
    ],
};

const KEY_RINGS: View = View {
    id: crate::key_rings::MODE,
    label: "Keyrings",
    tip: crate::key_rings::TIP,
    kind: Kind::Pick,
    opts: &[yes("Off", "off"), yes("Random", "random"), yes("Count", "count"), yes("Selection", "selection")],
};

const KEY_RING_COUNT: View = View {
    id: crate::key_rings::COUNT,
    label: "Keyring Dungeon Count",
    tip: "How many dungeons have a keyring when Keyrings is Count. The dungeons are picked at random. 8 means every dungeon and the Treasure Chest Game, when its keys are shuffled. Untested in game.",
    kind: Kind::Number(1, 8, true, ""),
    opts: &[],
};

const BOSS_KEYS: View = View {
    id: "shuffle_bosskeys",
    label: "Boss Key Shuffle",
    tip: "Start with - You start with all of them.\n\nVanilla - Their usual spots.\n\nOwn dungeon - Inside their own dungeon.\n\nAny dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.\n\nSame Region - In their dungeon or a nearby area.",
    kind: Kind::Pick,
    opts: &[
        yes("Start With", "remove"),
        yes("Vanilla", "vanilla"),
        yes("Own Dungeon", "dungeon"),
        yes("Any Dungeon", "any_dungeon"),
        yes("Overworld", "overworld"),
        yes("Anywhere", "keysanity"),
        yes("Same Region", "regional"),
    ],
};

const DUNGEON_REWARDS: View = View {
    id: "shuffle_dungeon_rewards",
    label: "Dungeon Rewards",
    tip: "Where the Spiritual Stones and Medallions are.\n\nVanilla - Each boss and Rauru give their usual one.\n\nEnd of dungeons - Shuffled among the bosses and Rauru.\n\nAnywhere - Anywhere, and the bosses and Rauru can give any item.

On an adult start, Door of Time Closed - Classic needs Dungeon Rewards shuffled, so you can find the Stones as an adult. Otherwise the closed choices need only the Song of Time. Untested in game.",
    kind: Kind::Pick,
    opts: &[needs("Vanilla", "vanilla", "starting_age!=adult|door_of_time_condition!=stones"), yes("End of dungeons", "dungeons"), yes("Anywhere", "anywhere")],
};

const GERUDO_KEYS: View = View {
    id: "shuffle_hideoutkeys",
    label: "Gerudo Fortress Keys",
    tip: "Vanilla - Their usual spots.\n\nAny dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.",
    kind: Kind::Pick,
    opts: &[yes("Vanilla", "vanilla"), broken("Any Dungeon", "any_dungeon"), broken("Overworld", "overworld"), broken("Anywhere", "keysanity")],
};

pub struct PortSection {
    pub label: &'static str,
    pub sub: &'static str,
    pub entries: &'static [Entry],
}

pub struct PortPage {
    pub id: &'static str,
    pub label: &'static str,
    pub sections: &'static [PortSection],
}

const fn port(label: &'static str, entries: &'static [Entry]) -> PortSection {
    PortSection { label, sub: "", entries }
}

const fn port_sub(label: &'static str, sub: &'static str, entries: &'static [Entry]) -> PortSection {
    PortSection { label, sub, entries }
}

pub const SOH_PORT: &str = "SOH Port";

pub const PORT: &[PortPage] = &[];

pub const MOVED: &[(&str, &[PortSection])] = &[
    ("win", &[LOGIC, ITEM_CHANGES, WIN_CONDITION, TRIFORCE_HUNT]),
    ("hints", HINTS_TAB),
    ("world", WORLD_TAB),
    ("dungeon", DUNGEONS_TAB),
    ("locations", LOCATIONS_TAB),
    ("experimental", EXPERIMENTAL_TAB),
    ("starting", STARTING_TAB),
    ("timesavers", TIMESAVERS_TAB),
];

/// A warning shown at the top of a page, above its settings.
pub const WARNINGS: &[(&str, &str)] = &[("experimental", UNSTABLE), ("difficulty", UNSTABLE)];

pub const UNSTABLE: &str = "These settings have known unexpected behavior that could lead to many seeds being unbeatable and other minor bugs.";

pub const HIDDEN: &[&str] = &[];

pub const NOTES: &[(&str, &str)] = &[
    ("starting_age", "Adult cannot be used with Door of Time Closed - Vanilla."),
    ("door_of_time_condition", "Closed - Vanilla cannot be used with Starting Age Adult. Closed - Classic on an adult start needs Dungeon Rewards shuffled."),
    ("shuffle_dungeon_rewards", "Vanilla cannot be used with Starting Age Adult and Door of Time Closed - Classic."),
    ("bridge", "Triforce Pieces needs Win Condition as Triforce Hunt."),
    ("shuffle_ganon_bosskey", "LACS - Triforce Pieces needs Win Condition as Triforce Hunt."),
];

const LOGIC: PortSection = port(
    "Logic",
    &[
        Entry::View(&NO_LOGIC),
        Entry::Plain(crate::slice::no_logic::GUARD),
        Entry::Plain(crate::dungeon_blockages::SETTING),
        Entry::Plain("bombchus_in_logic"),
        Entry::Plain("night_skulls_suns_song"),
        Entry::Plain(crate::skull_repeat::SHOPS),
    ],
);

const ITEM_CHANGES: PortSection = port(
    "Item changes",
    &[Entry::Plain(crate::arrow_gimmicks::BLUE), Entry::Plain(crate::arrow_gimmicks::SUN), Entry::Plain(crate::full_wallet::SETTING)],
);

const WIN_CONDITION: PortSection = port(
    "Win Condition",
    &[
        Entry::View(&WIN_CONDITION_PICK),
        Entry::Hidden(crate::triforce::GANON_SETTING),
        Entry::View(&GANON_BK),
        Entry::Plain("lacs_rewards"),
        Entry::Plain("lacs_medallions"),
        Entry::Plain(crate::triforce::LACS_COUNT),
        Entry::Hidden("ganon_bosskey_stones"),
        Entry::Hidden("ganon_bosskey_medallions"),
        Entry::Hidden("ganon_bosskey_rewards"),
        Entry::Hidden("ganon_bosskey_tokens"),
        Entry::Hidden("ganon_bosskey_hearts"),
    ],
);

// Kept as number views so the rows stay on the page, greyed with their Needs text, while the
// Win Condition is not a Triforce Hunt. A plain number row hides instead.
const TRIFORCE_COUNT: View = View {
    id: "triforce_count_per_world",
    label: "Triforce pieces in the pool",
    tip: "How many Triforce pieces are placed in the world, spread evenly from early to late.",
    kind: Kind::Number(1, crate::triforce::MAX_SETTING, true, ""),
    opts: &[],
};

const TRIFORCE_GOAL: View = View {
    id: "triforce_goal_per_world",
    label: "Triforce pieces needed",
    tip: "How many Triforce pieces you must collect. It cannot exceed the number in the pool.",
    kind: Kind::Number(1, crate::triforce::MAX_SETTING, true, ""),
    opts: &[],
};

const TRIFORCE_HUNT: PortSection = port(
    "Triforce Hunt",
    &[
        Entry::View(&TRIFORCE_COUNT),
        Entry::View(&TRIFORCE_GOAL),
        gray_pick(
            "Triforce Hunt Pieces Location",
            &["Any Dungeon", "Overworld", "Anywhere"],
            2,
            "Any dungeon - Inside any dungeon.\n\nOverworld - Outside dungeons.\n\nAnywhere - Anywhere.",
        ),
    ],
);

const GANONS_CASTLE: PortSection = port(
    "Ganon's Castle",
    &[
        Entry::View(&RAINBOW_BRIDGE),
        Entry::Plain("bridge_rewards"),
        Entry::Plain("bridge_medallions"),
        Entry::Plain(crate::triforce::BRIDGE_COUNT),
        Entry::Hidden("bridge_stones"),
        Entry::Hidden("bridge_tokens"),
        Entry::Hidden("bridge_hearts"),
        Entry::View(&TRIALS),
        Entry::View(&TRIAL_COUNT),
        Entry::Hidden("trials_random"),
    ],
);

const WORLD_TAB: &[PortSection] = &[
    port("Start", &[Entry::View(&STARTING_AGE), Entry::Plain(crate::spawn::SETTING)]),
    port(
        "Triggers",
        &[Entry::Plain("door_of_time_escape"), Entry::Plain("nocturne_trigger"), Entry::Plain("prelude_trigger"), Entry::Plain(crate::bombchu_open::SETTING)],
    ),
    GANONS_CASTLE,
    port(
        "Market",
        &[
            Entry::View(&DOOR_OF_TIME),
            Entry::Plain("door_of_time_song"),
            Entry::Hidden("open_door_of_time"),
            // Always on now (open_world::read); kept for old settings strings.
            Entry::Hidden("time_always_passes"),
        ],
    ),
    port("Kokiri Forest and Kakariko", &[Entry::View(&FOREST), Entry::Plain("open_kakariko")]),
    port("Zora's Domain", &[Entry::Plain(crate::open_world::WATERFALL), Entry::View(&ZORAS_FOUNTAIN), Entry::View(&JABU)]),
    port("Gerudo Valley", &[Entry::View(&GV_BRIDGE), Entry::View(&CARPENTERS)]),
    port(
        "Entrances and doors",
        &[Entry::View(&DUNGEON_ENTRANCES), gray_check("Lock Overworld Doors", "Wooden overworld doors are locked and need small keys.")],
    ),
];

const STARTING_TAB: &[PortSection] = &[
    port("Start", &[Entry::Plain("starting_hearts"), Entry::Plain("heart_pool"), Entry::Plain("start_reward")]),
    port("Songs", &[Entry::Plain("starting_songs")]),
    port("Items", &[Entry::Plain("starting_items")]),
];

const HINTS_TAB: &[PortSection] = &[
    port("Gossip Stones", &[Entry::Plain("gossip_hints")]),
    port("Character hints", &[Entry::Each(crate::npc_hints::SETTING)]),
    port("Rewards and shops", &[Entry::Plain(crate::prize_text::SETTING), Entry::Plain(crate::prize_text::REVEAL), Entry::Plain(crate::scrub_prices::HINT)]),
    port("Chests", &[Entry::Plain(crate::chest_size::SETTING)]),
];

const TIMESAVERS_TAB: &[PortSection] = &[
    port(
        "Cutscenes",
        &[
            Entry::Plain("skip_intro"),
            Entry::Plain("skip_cutscenes"),
            Entry::Plain("skip_story_scenes"),
            Entry::Plain("faster_chests"),
            Entry::Plain("skip_first_pickup_text"),
            Entry::Plain("skip_area_intros"),
        ],
    ),
    port(
        "Side quests",
        &[
            Entry::Plain("skip_child_zelda"),
            Entry::View(&EPONA),
            Entry::View(&PLANT_BEANS),
            Entry::Plain("skip_mask_quest"),
            Entry::Plain("anju_one_cucco"),
            Entry::Plain("skulls_by_day"),
            Entry::Plain("free_scarecrow"),
        ],
    ),
    port("Dungeons", &[Entry::Plain("deku_bridge_safe"), Entry::Plain("skip_tower_escape"), Entry::Plain("faster_blocks")]),
];

const DUNGEONS_TAB: &[PortSection] = &[
            port(
                "Dungeon Items",
                &[
                    Entry::View(&MAPS),
                    Entry::View(&SMALL_KEYS),
                    Entry::View(&BOSS_KEYS),
                    Entry::View(&DUNGEON_REWARDS),
                    Entry::View(&GERUDO_KEYS),
                ],
            ),
            port("Boss and Enemy Souls", &[Entry::Plain(crate::boss_souls::SETTING), Entry::Plain(crate::boss_souls::GANON_SETTING), Entry::Plain(crate::enemy_souls::SETTING), Entry::Plain(crate::enemy_souls::MODE_SETTING), Entry::Plain(crate::enemy_souls::START_SETTING)]),
            port("Keyrings", &[Entry::View(&KEY_RINGS), Entry::View(&KEY_RING_COUNT), Entry::Plain(crate::key_rings::PICK)]),
            port("Boss Shuffle", &[Entry::Plain(crate::boss_shuffle::SETTING)]),
        ];

const FREESTANDING: View = View {
    id: "shuffle_freestanding_items",
    label: "Freestanding Items",
    tip: "Items lying on the ground. Pieces of Heart are always shuffled.\n\nOff - Only Pieces of Heart.\n\nDungeons - Inside dungeons.\n\nOverworld - Outside dungeons.\n\nEverywhere - All of them.",
    kind: Kind::Pick,
    opts: &[yes("Off", "off"), broken("Dungeons", "dungeons"), broken("Overworld", "overworld"), yes("Everywhere", "all")],
};

const SKULLTULAS: View = View {
    id: "shuffle_skulltulas",
    label: "Gold Skulltulas",
    tip: "Off - Gold Skulltulas drop their tokens.\n\nEverywhere - Every Gold Skulltula drops a random item.\n\nOnly Dungeons - Gold Skulltulas in dungeons drop random items, the rest drop their tokens.",
    kind: Kind::Pick,
    opts: &[yes("Off", "off"), yes("Everywhere", crate::slice::skulls::ALL), yes("Only Dungeons", crate::slice::skulls::DUNGEONS)],
};

const COWS: View = View {
    id: "shuffle_cows",
    label: "Shuffle Cows",
    tip: "Each of the eight cows gives a random item the first time you talk to it. Milk works as usual.",
    kind: Kind::Check,
    opts: &[yes("Off", "false"), yes("On", "true")],
};

const SCRUBS: View = View {
    id: "shuffle_scrubs_a",
    label: "Shuffle Scrubs",
    tip: "Off - Only the Hyrule Field grotto scrub.\n\nOne-Time Sales - Also the Death Mountain Crater scrub and the two Lost Woods upgrade scrubs.\n\nAll - Every Business Scrub. Each sells its item once.",
    kind: Kind::Pick,
    opts: &[also("Off", "false", "shuffle_scrubs_b=false"), also("One-Time Sales", "true", "shuffle_scrubs_b=false"), also("All", "true", "shuffle_scrubs_b=true")],
};

const SCRUB_PRICES: View = View {
    id: "scrub_prices",
    label: "Scrubs Prices",
    tip: "Vanilla - The usual price.\n\nCheap Balanced - 0 to 95 rupees.\n\nFixed - The price set below.\n\nSet By Wallet - Each price needs a wallet picked by the weights set under it. Only scrubs with a single sale. Scrubs with a menu keep their price.\n\nBalanced and Range aren't built yet. Untested in game.",
    kind: Kind::Pick,
    opts: &[
        yes("Vanilla", "vanilla"),
        yes("Cheap Balanced", "cheap"),
        missing("Balanced"),
        yes("Fixed", "fixed"),
        missing("Range"),
        yes("Set By Wallet", "wallet"),
    ],
};

const SCRUB_FIXED: View = View {
    id: "scrub_price_fixed",
    label: "Scrubs Fixed Price",
    tip: "What every shuffled scrub costs when Scrubs Prices is Fixed.",
    kind: Kind::Number(0, 99, true, ""),
    opts: &[],
};

const MERCHANT_PRICES: View = View {
    id: "merchant_prices",
    label: "Merchant Prices",
    tip: "Vanilla - The usual price.\n\nCheap Balanced - 0 to 95 rupees.\n\nFixed - The price set below.\n\nSet By Wallet - Each price needs a wallet picked by the weights set under it.\n\nBalanced and Range aren't built yet. Untested in game.",
    kind: Kind::Pick,
    opts: &[
        yes("Vanilla", "vanilla"),
        yes("Cheap Balanced", "cheap"),
        missing("Balanced"),
        yes("Fixed", "fixed"),
        missing("Range"),
        yes("Set By Wallet", "wallet"),
    ],
};

const MERCHANT_FIXED: View = View {
    id: "merchant_price_fixed",
    label: "Merchant Fixed Price",
    tip: "What every shuffled merchant charges when Merchant Prices is Fixed.",
    kind: Kind::Number(0, 99, true, ""),
    opts: &[],
};

const FAIRY_PRICES: View = View {
    id: "fairy_prices",
    label: "Great Fairy Prices",
    tip: "What Great Fairies ask for.\n\nVanilla - Their usual offering.\n\nCheap Balanced - 0 to 95 rupees.\n\nFixed - The price set below.\n\nSet By Wallet - Each price needs a wallet picked by the weights set under it.\n\nBalanced and Range aren't built yet. Untested in game.",
    kind: Kind::Pick,
    opts: &[
        yes("Vanilla", "vanilla"),
        yes("Cheap Balanced", "cheap"),
        missing("Balanced"),
        yes("Fixed", "fixed"),
        missing("Range"),
        yes("Set By Wallet", "wallet"),
    ],
};

const FAIRY_FIXED: View = View {
    id: "fairy_price_fixed",
    label: "Great Fairy Fixed Price",
    tip: "What every Great Fairy asks when Great Fairy Prices is Fixed.",
    kind: Kind::Number(0, 99, true, ""),
    opts: &[],
};

const MERCHANTS: View = View {
    id: "shuffle_merchants",
    label: "Shuffle Merchants",
    tip: "Which merchants sell a random item.\n\nBean Merchant Only - The Bean Salesman.\n\nAll But Beans - Medigoron. Granny and the Carpet Salesman aren't built yet.\n\nAll - Both.\n\nThe Bean Salesman needs Skip Planting Beans on.",
    kind: Kind::Pick,
    opts: &[
        yes("Off", "off"),
        needs("Bean Merchant Only", "beans", "plant_beans"),
        yes("All But Beans", "no_beans"),
        needs("All", "all", "plant_beans"),
    ],
};

const SHOPSANITY: View = View {
    id: "shuffle_shops",
    label: "Shopsanity",
    tip: "Off - Shops sell their usual items.\n\n0 Items - Shop items are shuffled between shops.\n\n1-8 Items - Also 1 to 8 special deals per shop. From 5, some refills (bugs, fish, blue fire, potions) may not be sold anywhere. At 8 only one Bombchu shelf in the Bombchu Shop is not a deal.\n\nRandom - Also 0 to 8 special deals per shop, the Bombchu Shop at most 7 and the Kokiri Shop at least one.\n\nA special deal sells a random item once. Untested in game.",
    kind: Kind::Pick,
    opts: &[
        yes("Off", "off"),
        yes("0 Items", "shuffle"),
        yes("1 Item", "deals_1"),
        yes("2 Items", "deals_2"),
        yes("3 Items", "deals_3"),
        yes("4 Items", "deals_4"),
        yes("5 Items", "deals_5"),
        yes("6 Items", "deals_6"),
        yes("7 Items", "deals_7"),
        yes("8 Items", "deals_8"),
        yes("Random", "random"),
    ],
};

const BOMBCHU_BAG: View = View {
    id: crate::bombchu_bag::SETTING,
    label: "Bombchu Bag",
    tip: "Whether Bombchus need their own bag.

None - Bombchus use your Bomb Bag, as in the original game.

One Bag - Adds a Bombchu Bag that holds 40 Bombchus. Bombchus found before it turn into rupees.

Progressive Bag - Not available yet.",
    kind: Kind::Pick,
    opts: &[yes("None", "off"), yes("One Bag", "one"), missing("Progressive Bag")],
};

const SHOPSANITY_PRICES: View = View {
    id: "shopsanity_prices",
    label: "Shopsanity Prices",
    tip: "What special deals cost.\n\nAffordable - 10 rupees each.\n\nCheap - Up to 95 rupees.\n\nAdult Wallet - Up to 500 rupees.\n\nGiant's Wallet - Up to 995 rupees.\n\nSet By Wallet - Each deal needs a wallet picked by the weights set under it. Untested in game.",
    kind: Kind::Pick,
    opts: &[yes("Affordable", "affordable"), yes("Cheap", "cheap"), yes("Adult Wallet", "adult"), yes("Giant's Wallet", "giant"), yes("Set By Wallet", "wallet")],
};

pub const LOCATIONS_TAB: &[PortSection] = &[
    port(
        "Chests",
        &[
            Entry::Hidden("shuffle_chests"),
            Entry::Hidden("shuffle_boss_hearts"),
            Entry::Hidden("shuffle_cows_other"),
            Entry::Hidden("shuffle_rewards"),
            Entry::Hidden("shuffle_rewards_extra"),
            Entry::Hidden("shuffle_scrubs"),
            Entry::Hidden("shuffle_scrubs_b"),
        ],
    ),
    port(
        "Shops",
        &[
            Entry::View(&SHOPSANITY),
            Entry::View(&SHOPSANITY_PRICES),
            Entry::Plain("shop_wallet_none"),
            Entry::Plain("shop_wallet_child"),
            Entry::Plain("shop_wallet_adult"),
            Entry::Plain("shop_wallet_giant"),
            Entry::Plain("shop_wallet_affordable"),
            Entry::View(&SCRUBS),
            Entry::View(&SCRUB_PRICES),
            Entry::View(&SCRUB_FIXED),
            Entry::Plain("scrub_wallet_none"),
            Entry::Plain("scrub_wallet_child"),
            Entry::Plain("scrub_wallet_adult"),
            Entry::Plain("scrub_wallet_giant"),
            Entry::Plain("scrub_wallet_affordable"),
            Entry::View(&MERCHANTS),
            Entry::View(&MERCHANT_PRICES),
            Entry::View(&MERCHANT_FIXED),
            Entry::Plain("merchant_wallet_none"),
            Entry::Plain("merchant_wallet_child"),
            Entry::Plain("merchant_wallet_adult"),
            Entry::Plain("merchant_wallet_giant"),
            Entry::Plain("merchant_wallet_affordable"),
            Entry::View(&FAIRY_PRICES),
            Entry::View(&FAIRY_FIXED),
            Entry::Plain("fairy_wallet_none"),
            Entry::Plain("fairy_wallet_child"),
            Entry::Plain("fairy_wallet_adult"),
            Entry::Plain("fairy_wallet_giant"),
            Entry::Plain("fairy_wallet_affordable"),
        ],
    ),
    port(
        "Items",
        &[
            Entry::Plain("shuffle_songs"),
            Entry::Plain("song_harp_colors"),
            Entry::Plain("shuffle_ocarinas"),
            Entry::Plain("shuffle_kokiri_sword"),
            Entry::Plain(crate::master_sword::SETTING),
            Entry::Plain("shuffle_gerudo_card"),
        ],
    ),
    port(
        "Gold Skulltulas",
        &[Entry::View(&SKULLTULAS), Entry::Plain(crate::skull_repeat::SETTING), Entry::Plain(crate::skull_repeat::TOKENS)],
    ),
    port(
        "Item Pool",
        &[Entry::Plain(crate::frost::SETTING), Entry::Plain(crate::frost::COUNT), Entry::View(&BOMBCHU_BAG), Entry::Plain(crate::chu_drops::SETTING), Entry::Plain(crate::child_wallet::SETTING)],
    ),
    port(
        "Rewards",
        &[
            Entry::Plain("shuffle_potion_shop"),
            Entry::Plain("shuffle_weird_egg"),
            Entry::Plain("adult_trade_shuffle"),
            Entry::View(&COWS),
            Entry::Plain("shuffle_frog_songs"),
            Entry::Plain("shuffle_frog_bug_heart"),
            Entry::View(&BIG_POE),
        ],
    ),
    port("Treasure Chest Game", &[Entry::Plain(crate::slice::treasure::SETTING)]),
];

const EXPERIMENTAL_TAB: &[PortSection] = &[
    port(
        "Sanities",
        &[
            Entry::Plain("shuffle_pots"),
            Entry::Plain("shuffle_crates"),
            Entry::Plain("shuffle_rocks"),
            Entry::Plain("shuffle_grass"),
            Entry::Plain("shuffle_beehives"),
            Entry::Plain(crate::enemy_insanity::plan::SETTING),
            Entry::View(&FREESTANDING),
            Entry::Plain(crate::pot_slice::strict::SETTING),
        ],
    ),
    port_sub("Key Item Locations", "Items required to beat the game will only appear in the selected locations. Junk will fill the un-checked locations.", &[Entry::Plain("progression_places")]),
    port("Camera", &[Entry::Plain(crate::enhanced_camera::SETTING)]),
];

pub const RANDOMIZER: &str = "Randomizer";
pub const GAMEPLAY: &str = "Gameplay";
pub const IN_DEV: &str = "In Dev";
pub const DEBUG: &str = "Debug";

pub const MENU: &[Page] = &[
    Page { id: "win", label: "Logic / Goal", heading: RANDOMIZER, sections: &[] },
    Page {
        id: "world",
        label: "World",
        heading: RANDOMIZER,
        sections: &[],
    },
    Page {
        id: "dungeon",
        label: "Dungeons",
        heading: RANDOMIZER,
        sections: &[
            sec("Silver Rupees", &["shuffle_silver_rupees"]),
        ],
    },
    Page {
        id: "locations",
        label: "Shuffle",
        heading: RANDOMIZER,
        sections: &[],
    },
    Page {
        id: "experimental",
        label: "Experimental",
        heading: RANDOMIZER,
        sections: &[],
    },
    Page {
        id: "npcs",
        label: "NPCs and rewards",
        heading: RANDOMIZER,
        sections: &[
        ],
    },
    Page {
        id: "starting",
        label: "Starting inventory",
        heading: RANDOMIZER,
        sections: &[],
    },
    Page { id: "excluded", label: "Excluded locations", heading: RANDOMIZER, sections: &[sec("Excluded locations", &["disabled_locations"])] },
    Page {
        id: "timesavers",
        label: "Time savers",
        heading: GAMEPLAY,
        sections: &[],
    },
    Page {
        id: "tweaks",
        label: "Tweaks",
        heading: GAMEPLAY,
        sections: &[sec("Time of day", &["early_beds"]), sec("Link and Navi", &["navi_return", "bunny_hood", "disable_low_health_warnings"]), sec("Time travel", &[crate::sot_swap::SETTING])],
    },
    Page { id: "hints", label: "Hints", heading: GAMEPLAY, sections: &[] },
    Page {
        id: "difficulty",
        label: "Difficulty",
        heading: GAMEPLAY,
        sections: &[
            sec("Enemy strength", &["enemy_health", "enemy_damage", "enemy_speed", "enemy_regen", "enemies_respawn_sooner"]),
            sec("Enemy behavior", &["enemy_backup", "more_enemies", "enemy_randomizer", crate::difficulty::MINIBOSSES_ANYWHERE, crate::difficulty::RANDOM_SIZES, "enemy_gates", "volvagia_roams"]),
            sec("Allowed Enemies", &["enemy_groups"]),
            sec("Player", &["damage_taken", "no_z_targeting", "lose_heart_on_death", "random_fuses"]),
            sec("Environment", &["cucco_revenge", "fireball_storms", "shorter_timers"]),
            sec("Drops and healing", &["no_heart_drops", "no_ammo_drops", "no_gossip_fairies", "no_bottles_in_combat", "no_dupe_items", "fairy_helps_enemies"]),
            sec("Boss fights", &["boss_minibosses", "boss_minions"]),
            sec("Minigames", &["unbreakable_bowling_grass", "harder_talon_cuccos"]),
        ],
    },
    Page { id: "cosmetics", label: "Cosmetics", heading: GAMEPLAY, sections: &[sec("Looks", &["mega_like_likes"])] },
    Page { id: "seasonal", label: "Seasonal", heading: GAMEPLAY, sections: &[sec("Winter", &[crate::winter::SETTING])] },
    Page { id: "grottos", label: "Grotto Shuffle", heading: IN_DEV, sections: &[sec("Grotto Shuffle", &[crate::grotto_shuffle::SETTING])] },
    Page { id: "debug", label: "Debug", heading: DEBUG, sections: &[sec("Debug", &["debug_location_names", crate::difficulty::ONE_HIT]), sec("Spawn enemies", &["enemy_spawn_combo"])] },
];
pub fn problems(sch: &Schema) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut placed: Set<&str> = Set::new();
    let mut pages: Set<&str> = Set::new();
    let moved = MOVED.iter().flat_map(|(_, t)| t.iter());
    for p in PORT {
        if !pages.insert(p.id) {
            out.push(format!("menu page {} is listed twice", p.id));
        }
    }
    for s in PORT.iter().flat_map(|p| p.sections.iter()).chain(moved) {
        {
            for e in s.entries {
                let id: Option<&str> = match e {
                    Entry::View(v) => Some(v.id),
                    Entry::Hidden(id) | Entry::Plain(id) | Entry::Each(id) => Some(id),
                    Entry::Stub(..) => None,
                };
                if let Some(id) = id {
                    if !placed.insert(id) {
                        out.push(format!("setting {id} is placed in the menu more than once"));
                    }
                }
            }
        }
    }
    for p in MENU {
        if !pages.insert(p.id) {
            out.push(format!("menu page {} is listed twice", p.id));
        }
        for s in p.sections {
            for id in s.ids {
                if !placed.insert(id) {
                    out.push(format!("setting {id} is placed in the menu more than once"));
                }
            }
        }
    }
    for s in &sch.settings {
        if !placed.contains(s.id.as_str()) {
            out.push(format!("setting {} has no place in the settings menu (settings/menu.rs)", s.id));
        }
    }
    out
}

pub struct Control {
    pub page: &'static Page,
    pub view: Option<&'static View>,
}

pub fn control(id: &str) -> Option<Control> {
    MENU.iter().find_map(|page| {
        let moved: Option<Control> = MOVED.iter().filter(|(p, _)| *p == page.id).flat_map(|(_, tab)| tab.iter()).flat_map(|s| s.entries.iter()).find_map(|e| match e {
            Entry::View(v) if v.id == id => Some(Control { page, view: Some(v) }),
            Entry::Plain(x) | Entry::Each(x) if *x == id => Some(Control { page, view: None }),
            _ => None,
        });
        moved.or_else(|| page.sections.iter().flat_map(|s| s.ids.iter()).find(|x| **x == id && !HIDDEN.contains(x)).map(|_| Control { page, view: None }))
    })
}

pub fn menu_json(sch: &Schema) -> Json {
    let have: Set<&str> = sch.settings.iter().map(|s| s.id.as_str()).collect();
    let mut placed: Set<&str> = Set::new();
    let mut out: Vec<Json> = Vec::new();
    for p in PORT {
        let secs: Vec<Json> = port_secs(p.sections, &have, &mut placed);
        out.push(page_json(p.id, p.label, SOH_PORT, secs));
    }
    for p in MENU {
        let mut secs: Vec<Json> = match MOVED.iter().find(|(id, _)| *id == p.id) {
            Some((_, tab)) => port_secs(tab, &have, &mut placed),
            None => Vec::new(),
        };
        for s in p.sections {
            let all: Vec<&str> = s.ids.iter().copied().filter(|x| have.contains(x) && placed.insert(x)).collect();
            let (hidden, ids): (Vec<&str>, Vec<&str>) = all.into_iter().partition(|x| HIDDEN.contains(x));
            if !ids.is_empty() {
                let j: Json = Json::obj().with("label", s.label.into()).with("ids", Json::strs(ids.into_iter()));
                secs.push(if hidden.is_empty() { j } else { j.with("hidden", Json::strs(hidden.into_iter())) });
            }
        }
        if !secs.is_empty() {
            out.push(page_json(p.id, p.label, p.heading, secs));
        }
    }
    let left: Vec<&str> = sch.settings.iter().map(|s| s.id.as_str()).filter(|x| !placed.contains(x)).collect();
    if !left.is_empty() {
        let sec: Json = Json::obj().with("label", "Not placed yet".into()).with("ids", Json::strs(left.into_iter()));
        out.push(page_json("other", "Unsorted", IN_DEV, vec![sec]));
    }
    Json::Arr(out)
}

fn port_secs<'a>(sections: &'a [PortSection], have: &Set<&str>, placed: &mut Set<&'a str>) -> Vec<Json> {
    let mut secs: Vec<Json> = Vec::new();
    for s in sections {
        let mut ids: Vec<&str> = Vec::new();
        let mut hidden: Vec<&str> = Vec::new();
        let mut items: Vec<Json> = Vec::new();
        for e in s.entries {
            match e {
                Entry::View(v) if have.contains(v.id) && placed.insert(v.id) => {
                    ids.push(v.id);
                    items.push(Json::obj().with("id", v.id.into()).with("view", view_json(v)));
                }
                Entry::Hidden(id) if have.contains(id) && placed.insert(id) => hidden.push(id),
                Entry::Plain(id) if have.contains(id) && placed.insert(id) => {
                    ids.push(id);
                    items.push(Json::obj().with("id", (*id).into()));
                }
                Entry::Each(id) if have.contains(id) && placed.insert(id) => {
                    ids.push(id);
                    items.push(Json::obj().with("id", (*id).into()).with("each", true.into()));
                }
                Entry::View(_) | Entry::Hidden(_) | Entry::Plain(_) | Entry::Each(_) => {}
                Entry::Stub(label, w, tip) => items.push(stub_json(label, w).with("tip", (*tip).into())),
            }
        }
        if !items.is_empty() || !hidden.is_empty() {
            let mut sec: Json = Json::obj()
                .with("label", s.label.into())
                .with("ids", Json::strs(ids.into_iter()))
                .with("hidden", Json::strs(hidden.into_iter()))
                .with("items", Json::Arr(items));
            if !s.sub.is_empty() {
                sec = sec.with("sub", s.sub.into());
            }
            secs.push(sec);
        }
    }
    secs
}

fn view_json(v: &View) -> Json {
    let opts: Vec<Json> =
        v.opts.iter().map(|o| Json::obj().with("label", o.label.into()).with("ours", o.ours.into()).with("live", o.live.into()).with("needs", o.needs.into()).with("also", o.also.into())).collect();
    let mut j: Json = Json::obj().with("label", v.label.into()).with("tip", v.tip.into()).with("opts", Json::Arr(opts));
    if let Some((_, n)) = NOTES.iter().find(|(id, _)| *id == v.id) {
        j = j.with("note", (*n).into());
    }
    match v.kind {
        Kind::Pick => j.with("kind", "pick".into()),
        Kind::Check => j.with("kind", "check".into()),
        Kind::Steps(min, max) => j.with("kind", "steps".into()).with("min", min.into()).with("max", max.into()),
        Kind::Number(min, max, live, needs) => j.with("kind", "number".into()).with("min", min.into()).with("max", max.into()).with("live", live.into()).with("needs", needs.into()),
    }
}

fn stub_json(label: &str, w: &Widget) -> Json {
    let j: Json = Json::obj().with("stub", label.into());
    match w {
        Widget::Check => j.with("kind", "toggle".into()),
        Widget::Pick(opts, at) => j.with("kind", "choice".into()).with("choices", Json::strs(opts.iter().copied())).with("value", (*at as i64).into()),
        Widget::Slider(min, max, at) => j.with("kind", "number".into()).with("min", (*min).into()).with("max", (*max).into()).with("value", (*at).into()),
    }
}

fn page_json(id: &str, label: &str, heading: &str, secs: Vec<Json>) -> Json {
    let j: Json = Json::obj().with("id", id.into()).with("label", label.into()).with("heading", heading.into()).with("sections", Json::Arr(secs));
    match WARNINGS.iter().find(|(p, _)| *p == id) {
        Some((_, w)) => j.with("warning", (*w).into()),
        None => j,
    }
}

#[cfg(test)]
mod tests {
    use super::super::schema;
    use super::*;

    #[test]
    fn the_rainbow_bridge_always_open_choice_is_live_and_stones_and_tokens_are_not() {
        let o: &Opt = RAINBOW_BRIDGE.opts.iter().find(|o| o.label == "Always open").unwrap();
        assert!(o.live);
        assert_eq!(o.ours, "open");
        for l in ["Stones", "Tokens"] {
            assert!(!RAINBOW_BRIDGE.opts.iter().find(|o| o.label == l).unwrap().live, "{l}");
        }
    }

    #[test]
    fn every_setting_has_exactly_one_place_in_the_menu() {
        assert_eq!(problems(schema()), Vec::<String>::new());
    }

    #[test]
    fn exported_menu_lists_each_setting_once_and_skips_unknown_ids() {
        let sch: &Schema = schema();
        let j: Json = menu_json(sch);
        let mut seen: Vec<String> = Vec::new();
        for p in j.as_arr().unwrap() {
            for s in p.get("sections").and_then(|x| x.as_arr()).unwrap() {
                for id in s.get("ids").and_then(|x| x.as_arr()).unwrap() {
                    seen.push(id.as_str().unwrap().to_string());
                }
                for id in s.get("hidden").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default() {
                    seen.push(id.as_str().unwrap().to_string());
                }
            }
        }
        let mut want: Vec<String> = sch.settings.iter().map(|s| s.id.clone()).collect();
        seen.sort();
        want.sort();
        assert_eq!(seen, want);
    }

    #[test]
    fn the_sanities_and_key_items_sit_on_the_experimental_page_under_its_warning() {
        let j: Json = menu_json(schema());
        let p: &Json = j.as_arr().unwrap().iter().find(|p| p.get("id").and_then(|x| x.as_str()) == Some("experimental")).unwrap();
        assert!(p.get("warning").and_then(|x| x.as_str()).unwrap().contains("unbeatable"));
        let ids: Vec<&str> = p.get("sections").and_then(|x| x.as_arr()).unwrap().iter().flat_map(|s| s.get("ids").and_then(|x| x.as_arr()).unwrap().iter().map(|i| i.as_str().unwrap())).collect();
        assert_eq!(ids, vec!["shuffle_pots", "shuffle_crates", "shuffle_rocks", "shuffle_grass", "shuffle_beehives", "shuffle_enemy_items", "shuffle_freestanding_items", "sanity_logic_fix", "progression_places", crate::enhanced_camera::SETTING]);
        let labels: Vec<&str> = p.get("sections").and_then(|x| x.as_arr()).unwrap().iter().map(|s| s.get("label").and_then(|x| x.as_str()).unwrap()).collect();
        assert_eq!(labels, vec!["Sanities", "Key Item Locations", "Camera"]);
        let subs: Vec<Option<&str>> = p.get("sections").and_then(|x| x.as_arr()).unwrap().iter().map(|s| s.get("sub").and_then(|x| x.as_str())).collect();
        assert_eq!(subs, vec![None, Some("Items required to beat the game will only appear in the selected locations. Junk will fill the un-checked locations."), None]);
        assert!(!j.as_arr().unwrap().iter().any(|p| p.get("id").and_then(|x| x.as_str()) == Some("progression")));
    }

    #[test]
    fn former_in_dev_settings_have_their_homes_and_only_grotto_shuffle_stays_in_dev() {
        let in_dev: Vec<&str> = MENU.iter().filter(|p| p.heading == IN_DEV).map(|p| p.id).collect();
        assert_eq!(in_dev, vec!["grottos"]);
        assert_eq!(control(crate::enemy_souls::SETTING).map(|c| c.page.id), Some("dungeon"));
        for (id, page) in [
            ("starting_age", "world"),
            (crate::spawn::SETTING, "world"),
            (crate::boss_shuffle::SETTING, "dungeon"),
            (crate::slice::treasure::SETTING, "locations"),
            (crate::winter::SETTING, "seasonal"),
            (crate::child_wallet::SETTING, "locations"),
            ("shop_wallet_none", "locations"),
            ("fairy_wallet_affordable", "locations"),
            ("sleeping_waterfall", "world"),
            ("triforce_hunt", "win"),
            (crate::triforce::BRIDGE_COUNT, "world"),
            (crate::triforce::LACS_COUNT, "win"),
            (crate::boss_souls::GANON_SETTING, "dungeon"),
            (crate::boss_souls::SETTING, "dungeon"),
            (crate::enemy_souls::SETTING, "dungeon"),
            (crate::enemy_souls::MODE_SETTING, "dungeon"),
            (crate::enemy_souls::START_SETTING, "dungeon"),
            (crate::skull_repeat::SETTING, "locations"),
            (crate::sot_swap::SETTING, "tweaks"),
            (crate::enhanced_camera::SETTING, "experimental"),
            ("prize_text", "hints"),
            ("prize_reveal", "hints"),
        ] {
            assert_eq!(control(id).map(|c| c.page.id), Some(page), "{id}");
        }
        let j: Json = menu_json(schema());
        assert!(!j.as_arr().unwrap().iter().any(|x| x.get("id").and_then(|v| v.as_str()) == Some("other")));
    }

    #[test]
    fn every_soh_port_tab_is_exported_even_when_empty() {
        let j: Json = menu_json(schema());
        let port: Vec<&str> = j
            .as_arr()
            .unwrap()
            .iter()
            .filter(|p| p.get("heading").and_then(|x| x.as_str()) == Some(SOH_PORT))
            .map(|p| p.get("id").and_then(|x| x.as_str()).unwrap())
            .collect();
        assert_eq!(port, PORT.iter().map(|p| p.id).collect::<Vec<_>>());
    }

    fn rust_views() -> Vec<&'static View> {
        let moved = MOVED.iter().flat_map(|(_, t)| t.iter());
        PORT.iter()
            .flat_map(|p| p.sections.iter())
            .chain(moved)
            .flat_map(|s| s.entries.iter())
            .filter_map(|e| match e {
                Entry::View(v) => Some(*v),
                _ => None,
            })
            .collect()
    }

    fn json_views(j: &Json) -> Vec<(String, Json)> {
        let mut out: Vec<(String, Json)> = Vec::new();
        for p in j.as_arr().unwrap() {
            for s in p.get("sections").and_then(|x| x.as_arr()).unwrap() {
                for it in s.get("items").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default() {
                    if let (Some(id), Some(v)) = (it.get("id").and_then(|x| x.as_str()), it.get("view")) {
                        out.push((id.to_string(), v.clone()));
                    }
                }
            }
        }
        out
    }

    fn views(j: &Json) -> Vec<(String, Json)> {
        json_views(j)
    }

    fn view(id: &str) -> Json {
        let all: Vec<(String, Json)> = views(&menu_json(schema()));
        let hits: Vec<Json> = all.into_iter().filter(|(k, _)| k == id).map(|(_, v)| v).collect();
        assert_eq!(hits.len(), 1, "{id}");
        hits.into_iter().next().unwrap()
    }

    fn opts(v: &Json) -> Vec<(String, bool, String)> {
        opt_rows(v).into_iter().map(|(_, o, _, l, n)| (o, l, n)).collect()
    }

    fn opt_rows(v: &Json) -> Vec<(String, String, String, bool, String)> {
        v.get("opts")
            .and_then(|x| x.as_arr())
            .unwrap()
            .iter()
            .map(|o| {
                (
                    o.get("label").and_then(|x| x.as_str()).unwrap().to_string(),
                    o.get("ours").and_then(|x| x.as_str()).unwrap().to_string(),
                    o.get("also").and_then(|x| x.as_str()).unwrap().to_string(),
                    o.get("live").and_then(|x| x.as_bool()).unwrap(),
                    o.get("needs").and_then(|x| x.as_str()).unwrap().to_string(),
                )
            })
            .collect()
    }

    fn row(ours: &str, live: bool, needs: &str) -> (String, bool, String) {
        (ours.to_string(), live, needs.to_string())
    }

    #[test]
    fn starting_age_greys_only_adult_against_closed_vanilla() {
        let got: Vec<(String, bool, String)> = opts(&view("starting_age"));
        let want: Vec<(String, bool, String)> = vec![
            row("child", true, ""),
            row("adult", true, "door_of_time_condition!=vanilla"),
            row("random", true, ""),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn closed_vanilla_greys_against_an_adult_start_and_closed_classic_against_adult_with_vanilla_rewards() {
        let got: Vec<(String, bool, String)> = opts(&view("door_of_time_condition"));
        let want: Vec<(String, bool, String)> = vec![
            row("vanilla", true, "starting_age!=adult"),
            row("stones", true, "starting_age!=adult|shuffle_dungeon_rewards!=vanilla"),
            row("song", true, ""),
            row("open", true, ""),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn dungeon_rewards_vanilla_greys_against_an_adult_start_with_closed_classic() {
        let got: Vec<(String, bool, String)> = opts(&view("shuffle_dungeon_rewards"));
        let want: Vec<(String, bool, String)> = vec![
            row("vanilla", true, "starting_age!=adult|door_of_time_condition!=stones"),
            row("dungeons", true, ""),
            row("anywhere", true, ""),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn the_starting_age_door_and_dungeon_rewards_notes_name_their_locks() {
        let all: Vec<(String, Json)> = views(&menu_json(schema()));
        let notes: Vec<(String, String)> =
            all.iter().filter_map(|(id, v)| v.get("note").map(|n| (id.clone(), n.as_str().unwrap().to_string()))).collect();
        let want: Vec<(String, String)> = vec![
            ("starting_age".to_string(), "Adult cannot be used with Door of Time Closed - Vanilla.".to_string()),
            (
                "door_of_time_condition".to_string(),
                "Closed - Vanilla cannot be used with Starting Age Adult. Closed - Classic on an adult start needs Dungeon Rewards shuffled.".to_string(),
            ),
            (
                "shuffle_dungeon_rewards".to_string(),
                "Vanilla cannot be used with Starting Age Adult and Door of Time Closed - Classic.".to_string(),
            ),
            ("bridge".to_string(), "Triforce Pieces needs Win Condition as Triforce Hunt.".to_string()),
            ("shuffle_ganon_bosskey".to_string(), "LACS - Triforce Pieces needs Win Condition as Triforce Hunt.".to_string()),
        ];
        let mut got: Vec<(String, String)> = notes;
        let mut exp: Vec<(String, String)> = want;
        got.sort();
        exp.sort();
        assert_eq!(got, exp);
    }

    #[test]
    fn notes_name_only_views_that_exist() {
        let all: Vec<(String, Json)> = views(&menu_json(schema()));
        let ids: Vec<&str> = NOTES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids.len(), 5);
        for id in ids {
            assert!(all.iter().any(|(k, _)| k == id), "{id}");
        }
    }

    fn tip(id: &str) -> String {
        view(id).get("tip").and_then(|x| x.as_str()).unwrap().to_string()
    }

    fn says_the_adult_start_door_rule(id: &str, t: &str) {
        assert!(t.contains("Closed - Classic"), "{id}: {t}");
        assert!(t.contains("Dungeon Rewards"), "{id}: {t}");
        assert!(t.contains("shuffled"), "{id}: {t}");
        assert!(t.contains("only the Song of Time"), "{id}: {t}");
        assert!(!t.contains("whatever closed choice"), "{id}: {t}");
        assert!(!t.contains("a closed door needs only the Song of Time"), "{id}: {t}");
        assert!(!t.contains("a closed Door of Time needs only the Song of Time"), "{id}: {t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{id}: {t}");
    }

    #[test]
    fn the_starting_age_door_and_dungeon_rewards_tips_explain_closed_classic_on_an_adult_start() {
        let age: String = tip("starting_age");
        says_the_adult_start_door_rule("starting_age", &age);
        assert!(
            age.starts_with("Child - Start as a child in Kokiri Forest.\n\nAdult - Start as an adult in the Temple of Time with the Master Sword. Rauru's reward is yours from the start.\n\nRandom - The seed picks child or adult.\n\n"),
            "{age}"
        );
        assert!(age.contains("Adult cannot be used with Closed - Vanilla."), "{age}");
        assert!(age.contains("On an adult start, Kokiri Forest is open."), "{age}");
        assert!(age.ends_with("Untested in game."), "{age}");
        let door: String = tip("door_of_time_condition");
        says_the_adult_start_door_rule("door_of_time_condition", &door);
        assert!(
            door.starts_with("What opens the Door of Time. For the Closed choices, play the Song of Time at the altar once you meet the requirement.\n\nClosed - Vanilla - Clear Dodongo's Cavern and Jabu-Jabu's Belly.\n\nClosed - Classic - Hold all three Spiritual Stones.\n\nClosed - Song Only - Just play the Song of Time.\n\nOpen - The door is already open.\n\n"),
            "{door}"
        );
        assert!(door.contains("Closed - Vanilla cannot be used with Starting Age Adult."), "{door}");
        assert!(door.ends_with("Untested in game."), "{door}");
        let rew: String = tip("shuffle_dungeon_rewards");
        says_the_adult_start_door_rule("shuffle_dungeon_rewards", &rew);
        assert!(
            rew.starts_with("Where the Spiritual Stones and Medallions are.\n\nVanilla - Each boss and Rauru give their usual one.\n\nEnd of dungeons - Shuffled among the bosses and Rauru.\n\nAnywhere - Anywhere, and the bosses and Rauru can give any item."),
            "{rew}"
        );
    }

    #[test]
    fn the_kokiri_forest_tip_says_an_adult_start_opens_the_forest() {
        let tip: String = view("open_forest").get("tip").and_then(|x| x.as_str()).unwrap().to_string();
        assert!(tip.ends_with("On an adult start, Kokiri Forest is open. Untested in game."), "{tip}");
    }

    #[test]
    fn no_view_tip_or_note_has_a_semicolon_or_an_em_dash() {
        let all: Vec<(String, Json)> = views(&menu_json(schema()));
        assert!(all.len() > 2);
        for (id, v) in &all {
            for k in ["tip", "note"] {
                let t: &str = v.get(k).and_then(|x| x.as_str()).unwrap_or("");
                assert!(!t.contains(';') && !t.contains('\u{2014}'), "{id} {k}: {t}");
            }
        }
    }

    #[test]
    fn the_starting_age_view_tip_says_master_sword_shuffle_leaves_an_adult_start_with_no_sword() {
        let t: String = tip("starting_age");
        assert!(t.contains("Master Sword Shuffle"), "{t}");
        assert!(t.to_lowercase().contains("no sword"), "{t}");
        assert!(t.ends_with("Untested in game."), "{t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
    }

    #[test]
    fn shuffle_scrubs_offers_off_one_time_sales_and_all_and_all_also_turns_on_the_menu_scrubs() {
        let got: Vec<(&str, &str, &str, bool, &str)> = SCRUBS.opts.iter().map(|o| (o.label, o.ours, o.also, o.live, o.needs)).collect();
        let want: Vec<(&str, &str, &str, bool, &str)> = vec![
            ("Off", "false", "shuffle_scrubs_b=false", true, ""),
            ("One-Time Sales", "true", "shuffle_scrubs_b=false", true, ""),
            ("All", "true", "shuffle_scrubs_b=true", true, ""),
        ];
        assert_eq!(got, want);
        let j: Json = menu_json(schema());
        let vs: Vec<(String, Json)> = json_views(&j);
        let hits: Vec<&(String, Json)> = vs.iter().filter(|(id, _)| id == "shuffle_scrubs_a").collect();
        assert_eq!(hits.len(), 1);
        let rows: Vec<(String, String, String, bool, String)> = opt_rows(&hits[0].1);
        let want_json: Vec<(String, String, String, bool, String)> = want.iter().map(|(a, b, c, d, e)| (a.to_string(), b.to_string(), c.to_string(), *d, e.to_string())).collect();
        assert_eq!(rows, want_json);
    }

    #[test]
    fn every_other_view_has_an_empty_also_on_every_option() {
        let vs: Vec<&View> = rust_views();
        assert!(vs.len() > 5, "{}", vs.len());
        for v in vs.iter().filter(|v| v.id != "shuffle_scrubs_a" && v.id != "skip_ganon_trials" && v.id != "triforce_hunt") {
            for o in v.opts {
                assert_eq!(o.also, "", "{} {}", v.id, o.label);
            }
        }
        let j: Json = menu_json(schema());
        let jv: Vec<(String, Json)> = json_views(&j);
        assert!(jv.len() > 5, "{}", jv.len());
        let mut seen: usize = 0;
        for (id, v) in jv.iter() {
            for (label, _, also, _, _) in opt_rows(v) {
                seen += 1;
                if id != "shuffle_scrubs_a" && id != "skip_ganon_trials" && id != "triforce_hunt" {
                    assert_eq!(also, "", "{id} {label}");
                }
            }
        }
        assert!(seen > 10, "{seen}");
    }

    #[test]
    fn every_also_names_a_toggle_setting_with_a_true_or_false_value() {
        let sch: &Schema = schema();
        let mut n: usize = 0;
        for v in rust_views() {
            for o in v.opts.iter().filter(|o| !o.also.is_empty()) {
                for part in o.also.split(',') {
                    let (id, val): (&str, &str) = part.split_once('=').unwrap_or_else(|| panic!("{} {}: {part}", v.id, o.label));
                    let s: &super::super::model::Setting = sch.get(id).unwrap_or_else(|| panic!("{} {}: {id} is not a setting", v.id, o.label));
                    assert_eq!(s.kind, super::super::model::Kind::Toggle, "{} {}: {id}", v.id, o.label);
                    assert!(val == "true" || val == "false", "{} {}: {val}", v.id, o.label);
                    n += 1;
                }
            }
        }
        assert!(n >= 3, "{n}");
    }

    #[test]
    fn the_shuffle_scrubs_tip_has_one_line_per_option() {
        let lines: Vec<&str> = SCRUBS.tip.split("\n\n").collect();
        assert_eq!(lines.len(), SCRUBS.opts.len());
        for (l, o) in lines.iter().zip(SCRUBS.opts) {
            assert!(l.starts_with(&format!("{} - ", o.label)), "{l}");
        }
        assert!(!SCRUBS.tip.contains("Not built yet"));
        assert!(lines[2].contains("Every Business Scrub") && lines[2].contains("sells its item once"), "{}", lines[2]);
        assert!(!SCRUBS.tip.contains("ntested"));
    }

    #[test]
    fn the_menu_scrub_setting_stays_hidden_in_the_locations_tab() {
        assert_eq!(problems(schema()), Vec::<String>::new());
        let hidden: usize = LOCATIONS_TAB.iter().flat_map(|s| s.entries.iter()).filter(|e| matches!(e, Entry::Hidden("shuffle_scrubs_b"))).count();
        assert_eq!(hidden, 1);
        let j: Json = menu_json(schema());
        let mut shown: usize = 0;
        let mut hid: usize = 0;
        for p in j.as_arr().unwrap() {
            for s in p.get("sections").and_then(|x| x.as_arr()).unwrap() {
                shown += s.get("ids").and_then(|x| x.as_arr()).unwrap().iter().filter(|x| x.as_str() == Some("shuffle_scrubs_b")).count();
                hid += s.get("hidden").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default().iter().filter(|x| x.as_str() == Some("shuffle_scrubs_b")).count();
            }
        }
        assert_eq!((shown, hid), (0, 1));
    }

    fn view_of(j: &Json, id: &str) -> Json {
        let vs: Vec<(String, Json)> = json_views(j);
        let hits: Vec<&(String, Json)> = vs.iter().filter(|(x, _)| x == id).collect();
        assert_eq!(hits.len(), 1, "{id}");
        hits[0].1.clone()
    }

    #[test]
    fn the_wallet_weights_sit_under_their_price_in_the_shuffle_shops_section_and_hide_while_off() {
        assert!(!MENU.iter().any(|p| p.id == "wallet_prices"));
        let shops: &PortSection = LOCATIONS_TAB.iter().find(|s| s.label == "Shops").unwrap();
        let ids: Vec<&str> = shops
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::View(v) => Some(v.id),
                Entry::Plain(x) => Some(*x),
                _ => None,
            })
            .collect();
        for (key, after) in [("shop", "shopsanity_prices"), ("scrub", "scrub_price_fixed"), ("merchant", "merchant_price_fixed"), ("fairy", "fairy_price_fixed")] {
            let at: usize = ids.iter().position(|x| *x == after).unwrap();
            let want: Vec<String> = ["none", "child", "adult", "giant", "affordable"].iter().map(|k| format!("{key}_wallet_{k}")).collect();
            let got: Vec<String> = ids[at + 1..at + 6].iter().map(|x| x.to_string()).collect();
            assert_eq!(got, want, "{key}");
        }
        for n in 263..=282u16 {
            let s: &super::super::model::Setting = schema().by_num(n).unwrap_or_else(|| panic!("no setting {n}"));
            assert!(ids.contains(&s.id.as_str()), "{n} {}", s.id);
            assert_eq!(control(&s.id).map(|c| c.page.id), Some("locations"), "{}", s.id);
            assert!(s.kind == super::super::model::Kind::Number || s.hide_off, "{} hides while Set By Wallet is not picked", s.id);
            assert!(s.deps.iter().any(|d| d.cond == super::super::model::Cond::Is(super::super::model::Value::s("wallet"))), "{}", s.id);
        }
        assert_eq!(problems(schema()), Vec::<String>::new());
        for v in [&SHOPSANITY_PRICES, &SCRUB_PRICES, &MERCHANT_PRICES, &FAIRY_PRICES] {
            assert!(!v.tip.contains("Set By Wallet prices page"), "{}", v.id);
        }
    }

    #[test]
    fn triforce_choices_and_rows_need_the_triforce_hunt_win_condition() {
        assert_eq!(RAINBOW_BRIDGE.opts.iter().find(|o| o.ours == crate::triforce::BRIDGE_VALUE).map(|o| o.needs), Some("triforce_hunt"));
        assert_eq!(GANON_BK.opts.iter().find(|o| o.ours == crate::triforce::LACS_VALUE).map(|o| o.needs), Some("triforce_hunt"));
        for id in ["triforce_count_per_world", "triforce_goal_per_world", crate::triforce::GANON_SETTING] {
            assert_eq!(schema().get(id).unwrap().needs_text, "Win Condition as Triforce Hunt", "{id}");
        }
        for v in [&TRIFORCE_COUNT, &TRIFORCE_GOAL] {
            let s = schema().get(v.id).unwrap();
            assert_eq!((v.label, v.tip), (s.label.as_str(), s.tip.as_str()), "{}", v.id);
            assert_eq!(control(v.id).map(|c| c.page.id), Some("win"), "{}", v.id);
            let Kind::Number(min, max, live, needs) = v.kind else { panic!("{} is not a number view", v.id) };
            assert_eq!((min, max, live, needs), (s.min, s.max, true, ""), "{}", v.id);
        }
        let j: Json = crate::settings::export::schema_json(schema(), &[]);
        let row: &Json = j.get("settings").and_then(|x| x.as_arr()).unwrap().iter().find(|x| x.get("id").and_then(|v| v.as_str()) == Some("triforce_goal_per_world")).unwrap();
        assert_eq!(row.get("needs_text").and_then(|x| x.as_str()), Some("Win Condition as Triforce Hunt"));
    }

    #[test]
    fn the_shopsanity_view_lists_off_0_to_8_items_and_random_all_live() {
        let j: Json = menu_json(schema());
        let rows: Vec<(String, String, bool)> = opt_rows(&view_of(&j, "shuffle_shops")).into_iter().map(|(l, o, _, live, _)| (l, o, live)).collect();
        let want: Vec<(String, String, bool)> = [
            ("Off", "off"),
            ("0 Items", "shuffle"),
            ("1 Item", "deals_1"),
            ("2 Items", "deals_2"),
            ("3 Items", "deals_3"),
            ("4 Items", "deals_4"),
            ("5 Items", "deals_5"),
            ("6 Items", "deals_6"),
            ("7 Items", "deals_7"),
            ("8 Items", "deals_8"),
            ("Random", "random"),
        ]
        .iter()
        .map(|(l, o)| (l.to_string(), o.to_string(), true))
        .collect();
        assert_eq!(rows, want);
    }

    #[test]
    fn each_price_view_has_a_live_set_by_wallet_option_and_none_is_not_built() {
        let j: Json = menu_json(schema());
        for id in ["shopsanity_prices", "scrub_prices", "merchant_prices", "fairy_prices"] {
            let rows: Vec<(String, String, String, bool, String)> = opt_rows(&view_of(&j, id));
            let hits: Vec<&(String, String, String, bool, String)> = rows.iter().filter(|r| r.0 == "Set By Wallet").collect();
            assert_eq!(hits.len(), 1, "{id}: {rows:?}");
            assert_eq!((hits[0].1.as_str(), hits[0].3), ("wallet", true), "{id}");
            assert!(schema().get(id).unwrap().choice_index("wallet").is_some(), "{id}");
        }
        for (id, v) in json_views(&j) {
            for (label, _, _, live, _) in opt_rows(&v) {
                assert!(!(label == "Set By Wallet" && !live), "{id} lists Set By Wallet as not built");
            }
        }
    }

    #[test]
    fn the_shop_and_price_view_tips_end_untested_in_game_with_no_semicolon_or_em_dash() {
        for v in [&SHOPSANITY, &SHOPSANITY_PRICES, &SCRUB_PRICES, &MERCHANT_PRICES, &FAIRY_PRICES] {
            assert!(v.tip.ends_with("Untested in game."), "{}: {}", v.id, v.tip);
            assert!(!v.tip.contains(';') && !v.tip.contains('\u{2014}'), "{}: {}", v.id, v.tip);
        }
    }

    #[test]
    fn ganons_trials_offers_skip_set_number_and_random_and_random_turns_on_the_random_toggle() {
        let got: Vec<(&str, &str, &str, bool, &str)> = TRIALS.opts.iter().map(|o| (o.label, o.ours, o.also, o.live, o.needs)).collect();
        let want: Vec<(&str, &str, &str, bool, &str)> = vec![
            ("Skip", "true", "trials_random=false", true, ""),
            ("Set Number", "false", "trials_random=false", true, ""),
            ("Random", "false", "trials_random=true", true, ""),
        ];
        assert_eq!(got, want);
        let j: Json = menu_json(schema());
        let vs: Vec<(String, Json)> = json_views(&j);
        let hits: Vec<&(String, Json)> = vs.iter().filter(|(id, _)| id == "skip_ganon_trials").collect();
        assert_eq!(hits.len(), 1);
        let rows: Vec<(String, String, String, bool, String)> = opt_rows(&hits[0].1);
        let want_json: Vec<(String, String, String, bool, String)> = want.iter().map(|(a, b, c, d, e)| (a.to_string(), b.to_string(), c.to_string(), *d, e.to_string())).collect();
        assert_eq!(rows, want_json);
        let lines: Vec<&str> = TRIALS.tip.split("\n\n").collect();
        assert_eq!(lines.len(), TRIALS.opts.len());
        for (l, o) in lines.iter().zip(TRIALS.opts) {
            assert!(l.starts_with(&format!("{} - ", o.label)), "{l}");
        }
    }

    #[test]
    fn the_random_trials_setting_is_hidden_in_the_section_of_the_trials_count() {
        assert_eq!(problems(schema()), Vec::<String>::new());
        let hidden: usize = GANONS_CASTLE.entries.iter().filter(|e| matches!(e, Entry::Hidden("trials_random"))).count();
        let count: usize = GANONS_CASTLE.entries.iter().filter(|e| matches!(e, Entry::View(v) if v.id == "trials")).count();
        assert_eq!((hidden, count), (1, 1));
        let j: Json = menu_json(schema());
        let mut shown: usize = 0;
        let mut hid: usize = 0;
        let mut beside: usize = 0;
        for p in j.as_arr().unwrap() {
            for s in p.get("sections").and_then(|x| x.as_arr()).unwrap() {
                let ids: Vec<Json> = s.get("ids").and_then(|x| x.as_arr()).unwrap().to_vec();
                let hs: Vec<Json> = s.get("hidden").and_then(|x| x.as_arr()).map(|a| a.to_vec()).unwrap_or_default();
                shown += ids.iter().filter(|x| x.as_str() == Some("trials_random")).count();
                let h: usize = hs.iter().filter(|x| x.as_str() == Some("trials_random")).count();
                hid += h;
                if h > 0 && ids.iter().any(|x| x.as_str() == Some("trials")) {
                    beside += 1;
                }
            }
        }
        assert_eq!((shown, hid, beside), (0, 1, 1));
    }

    #[test]
    fn the_trials_count_view_needs_random_off_and_every_other_number_view_needs_nothing() {
        let Kind::Number(min, max, _, n) = TRIAL_COUNT.kind else { panic!("trials is not a number view") };
        assert_eq!((TRIAL_COUNT.id, min, max, n), ("trials", 0, 6, "!trials_random"));
        let mut others: usize = 0;
        for v in rust_views().into_iter().filter(|v| v.id != "trials") {
            if let Kind::Number(_, _, _, n) = v.kind {
                assert_eq!(n, "", "{}", v.id);
                others += 1;
            }
        }
        assert!(others >= 1, "{others}");
        let j: Json = menu_json(schema());
        let mut seen: Vec<(String, String)> = Vec::new();
        for (id, v) in json_views(&j) {
            if v.get("kind").and_then(|x| x.as_str()) == Some("number") {
                seen.push((id.clone(), v.get("needs").and_then(|x| x.as_str()).unwrap_or_else(|| panic!("{id} has no needs")).to_string()));
            }
        }
        let trials: Vec<&(String, String)> = seen.iter().filter(|(id, _)| id == "trials").collect();
        assert_eq!(trials, vec![&("trials".to_string(), "!trials_random".to_string())]);
        for (id, n) in seen.iter().filter(|(id, _)| id != "trials") {
            assert_eq!(n, "", "{id}");
        }
        assert!(seen.len() >= 2, "{seen:?}");
    }

    #[test]
    fn the_keyring_count_view_goes_from_one_to_eight_like_its_setting() {
        let Kind::Number(min, max, _, _) = KEY_RING_COUNT.kind else { panic!("the keyring count is not a number view") };
        let s: &crate::settings::Setting = schema().get(crate::key_rings::COUNT).unwrap();
        assert_eq!((min, max), (1, 8));
        assert_eq!((s.min, s.max), (min, max));
    }
}
