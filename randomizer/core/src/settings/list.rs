use super::model::{Group, Schema, Setting, Tag, Value};

pub const SCHEMA_VERSION: u32 = 1;

/// Setting numbers and ids that are gone. An old settings string or file that carries one
/// still imports, with a warning that its value is ignored, and no setting may reuse them.
/// 55 and 92 (remake only chests and pots) now follow Chests, Pots and Crates. 53 (the trade hand
/// ins gave one extra item, the trade items stayed) turns 171 on instead
/// (crate::open_world::trade_shuffle::merge_old). 52 (Gold Skulltulas with confident or pooled
/// matches) became 220 (crate::slice::skulls::merge_old). 153 (More owl rides) is gone and always off.
pub const RETIRED: [(u16, &str); 18] = [
    (crate::difficulty::ENCOUNTERS_NUM, crate::difficulty::ENCOUNTERS),
    (crate::difficulty::ZORA_AMBUSH_NUM, crate::difficulty::ZORA_AMBUSH),
    (crate::difficulty::BEAN_PITCH_NUM, crate::difficulty::BEAN_PITCH),
    (crate::difficulty::SIZES_NUM, crate::difficulty::SIZES),
    (crate::difficulty::SIZES_HEALTH_NUM, crate::difficulty::SIZES_HEALTH),
    crate::open_world::trade_shuffle::OLD,
    crate::slice::skulls::OLD,
    (crate::qol::owl::NUM, crate::qol::owl::SETTING),
    (55, "shuffle_remake_chests"),
    (63, "shop_deal_gear"),
    (92, "shuffle_remake_pots"),
    (106, crate::short_get::SETTING),
    crate::shops::plan::OLD[0],
    crate::shops::plan::OLD[1],
    crate::shops::plan::OLD[2],
    crate::shops::plan::OLD[3],
    crate::enemy_rando::swap_mix::OLD,
    crate::skull_repeat::OLD,
];

pub fn retired_num(num: u16) -> Option<&'static str> {
    RETIRED.iter().find(|r| r.0 == num).map(|r| r.1)
}

pub fn retired_id(id: &str) -> bool {
    RETIRED.iter().any(|r| r.1 == id)
}

fn group(id: &str, label: &str, tip: &str) -> Group {
    Group { id: id.to_string(), label: label.to_string(), tip: tip.to_string() }
}

fn where_checks(s: Setting) -> Setting {
    s.opt("off", "Off", "Original items.")
        .opt("overworld", "Overworld only", "Only outside dungeons.")
        .opt("dungeons", "Dungeons only", "Only inside dungeons.")
        .opt("all", "Everywhere", "All of them.")
}

fn key_places(s: Setting) -> Setting {
    s.opt("remove", "Removed", "The item is removed and the doors it opens start unlocked.")
        .opt("vanilla", "Vanilla spot", "The item stays in its original location.")
        .opt("dungeon", "Own dungeon", "The item appears somewhere in its own dungeon.")
        .opt("regional", "Same region", "The item appears in its dungeon or a nearby area.")
        .opt("overworld", "Overworld only", "The item appears outside of dungeons.")
        .opt("any_dungeon", "Any dungeon", "The item appears in any dungeon.")
        .opt("keysanity", "Anywhere", "The item can appear anywhere in the world.")
}

fn reward_goal(s: Setting) -> Setting {
    s.opt("stones", "Spiritual Stones", "Collect a set number of Spiritual Stones.")
        .opt("medallions", "Medallions", "Collect a set number of Medallions.")
        .opt("dungeons", "Dungeon rewards", "Collect a set number of Stones and Medallions together.")
        .opt("tokens", "Gold Skulltula Tokens", "Collect a set number of Gold Skulltula Tokens.")
        .opt("hearts", "Hearts", "Reach a set number of heart containers.")
}

fn bridge() -> Vec<Setting> {
    let b: Setting = reward_goal(
        Setting::choice(24, "bridge", "goal", "Rainbow Bridge", "vanilla")
            .tag(Tag::Core)
            .tip("What it takes to make the Rainbow Bridge to Ganon's Castle appear.")
            .opt("open", "Always open", "Needs nothing. The bridge appears when you walk up to it as an adult.")
            .opt("vanilla", "Vanilla", "Defeat Bongo Bongo and Twinrova."),
    )
    .opt("random", "Random", "A random requirement other than tokens is chosen.")
    .opt(crate::triforce::BRIDGE_VALUE, "Triforce Pieces", "Collect a set number of Triforce Pieces. Needs Win Condition as Triforce Hunt. Experimental.");
    vec![
        b,
        Setting::number(crate::triforce::BRIDGE_NUM, crate::triforce::BRIDGE_COUNT, "goal", "Triforce Pieces for the bridge", 20, 1, crate::triforce::MAX_SETTING)
            .tip("How many Triforce Pieces open the bridge. It cannot exceed the number in the pool.")
            .when("bridge", crate::triforce::BRIDGE_VALUE),
        Setting::number(25, "bridge_stones", "goal", "Stones for the bridge", 3, 0, 3)
            .tip("How many Spiritual Stones open the bridge.")
            .when("bridge", "stones"),
        Setting::number(26, "bridge_medallions", "goal", "Medallions for the bridge", 6, 0, 6)
            .tip("How many Medallions open the bridge.")
            .when("bridge", "medallions"),
        Setting::number(27, "bridge_rewards", "goal", "Rewards for the bridge", 9, 0, 9)
            .tip("How many Stones and Medallions open the bridge.")
            .when("bridge", "dungeons"),
        Setting::number(28, "bridge_tokens", "goal", "Tokens for the bridge", 100, 0, 100)
            .tip("How many Gold Skulltula Tokens open the bridge.")
            .when("bridge", "tokens"),
        Setting::number(29, "bridge_hearts", "goal", "Hearts for the bridge", 20, 4, 20)
            .tip("How many hearts open the bridge.")
            .when("bridge", "hearts"),
    ]
}

fn ganon_key() -> Vec<Setting> {
    let k: Setting = reward_goal(key_places(
        Setting::choice(18, "shuffle_ganon_bosskey", "keys", "Ganon's Boss Key", "dungeon")
            .tag(Tag::Core)
            .tip("Where Ganon's Castle Boss Key is, or what earns it.")
            .opt(crate::lacs_key::VALUE, "LACS - Dungeon Rewards", "Zelda gives the key in the Light Arrows Cutscene, which plays once you hold a set number of Stones and Medallions together. The Light Arrows are shuffled into the item pool. Experimental.")
            .opt(crate::medal_gate::LACS_MEDALLIONS_VALUE, "LACS - Medallions", "Zelda gives the key in the Light Arrows Cutscene, which plays once you hold a set number of Medallions. The Light Arrows are shuffled into the item pool. Experimental."),
    ))
    .opt(crate::triforce::LACS_VALUE, "LACS - Triforce Pieces", "Zelda gives the key in the Light Arrows Cutscene, which plays once you hold a set number of Triforce Pieces. Needs Win Condition as Triforce Hunt. The Light Arrows are shuffled into the item pool. Experimental.");
    vec![
        k,
        Setting::number(crate::triforce::LACS_NUM, crate::triforce::LACS_COUNT, "keys", "Triforce Pieces for the Light Arrows Cutscene", 20, 1, crate::triforce::MAX_SETTING)
            .tip("How many Triforce Pieces make the Light Arrows Cutscene play, which then gives Ganon's Boss Key. It cannot exceed the number in the pool.")
            .when("shuffle_ganon_bosskey", crate::triforce::LACS_VALUE),
        Setting::number(19, "ganon_bosskey_stones", "keys", "Stones for the key", 3, 0, 3)
            .tip("How many Spiritual Stones award the key.")
            .when("shuffle_ganon_bosskey", "stones"),
        Setting::number(20, "ganon_bosskey_medallions", "keys", "Medallions for the key", 6, 0, 6)
            .tip("How many Medallions award the key.")
            .when("shuffle_ganon_bosskey", "medallions"),
        Setting::number(21, "ganon_bosskey_rewards", "keys", "Rewards for the key", 9, 0, 9)
            .tip("How many Stones and Medallions together award the key.")
            .when("shuffle_ganon_bosskey", "dungeons"),
        Setting::number(22, "ganon_bosskey_tokens", "keys", "Tokens for the key", 100, 0, 100)
            .tip("How many Gold Skulltula Tokens award the key.")
            .when("shuffle_ganon_bosskey", "tokens"),
        Setting::number(23, "ganon_bosskey_hearts", "keys", "Hearts for the key", 20, 4, 20)
            .tip("How many hearts award the key.")
            .when("shuffle_ganon_bosskey", "hearts"),
    ]
}

fn starting_items() -> Setting {
    Setting::multi(36, "starting_items", "starting", "Starting items")
        .tip("Items you start with. They are taken out of the item pool. For upgrades, tick the highest tier you want. Bags start full.")
        .opts(&[
            ("ocarina", "Ocarina"),
            ("slingshot", "Slingshot"),
            ("boomerang", "Boomerang"),
            ("bow", "Bow"),
            ("bomb_bag", "Bomb Bag"),
            ("bombchus", "Bombchu Bag"),
            ("hookshot", "Hookshot"),
            ("longshot", "Longshot"),
            ("megaton_hammer", "Megaton Hammer"),
            ("lens_of_truth", "Lens of Truth"),
            ("magic_meter", "Magic Meter"),
            ("dins_fire", "Din's Fire"),
            ("farores_wind", "Farore's Wind"),
            ("nayrus_love", "Nayru's Love"),
            ("fire_arrows", "Fire Arrows"),
            ("ice_arrows", "Ice Arrows"),
            ("light_arrows", "Light Arrows"),
            ("iron_boots", "Iron Boots"),
            ("hover_boots", "Hover Boots"),
            ("goron_tunic", "Goron Tunic"),
            ("zora_tunic", "Zora Tunic"),
            ("mirror_shield", "Mirror Shield"),
            ("bottle", "Empty Bottle"),
            ("magic_beans", "Magic Beans"),
            ("zeldas_letter", "Zelda's Letter"),
            ("stone_of_agony", "Echo Gem (Stone of Agony)"),
            ("gerudo_card", "Gerudo Card"),
            ("goron_bracelet", "Goron's Bracelet"),
            ("silver_scale", "Silver Scale"),
            ("adult_wallet", "Adult's Wallet"),
            ("kokiri_sword", "Kokiri Sword"),
            ("deku_shield", "Deku Shield"),
            ("big_bullet_bag", "Big Bullet Bag"),
            ("biggest_bullet_bag", "Biggest Bullet Bag"),
            ("big_quiver", "Big Quiver"),
            ("biggest_quiver", "Biggest Quiver"),
            ("big_bomb_bag", "Big Bomb Bag"),
            ("biggest_bomb_bag", "Biggest Bomb Bag"),
            ("deku_sticks", "Deku Sticks"),
            ("big_stick_bag", "Bigger Stick Capacity"),
            ("biggest_stick_bag", "Biggest Stick Capacity"),
            ("deku_nuts", "Deku Nuts"),
            ("big_nut_bag", "Bigger Nut Capacity"),
            ("biggest_nut_bag", "Biggest Nut Capacity"),
            ("silver_gauntlets", "Silver Gauntlets"),
            ("golden_gauntlets", "Golden Gauntlets"),
            ("golden_scale", "Golden Scale"),
            ("giant_wallet", "Giant's Wallet"),
            ("double_magic", "Double Magic"),
            ("ocarina_of_time", "Ocarina of Time"),
            ("two_bottles", "Two Empty Bottles"),
            ("three_bottles", "Three Empty Bottles"),
            ("four_bottles", "Four Empty Bottles"),
            ("hylian_shield", "Hylian Shield"),
            ("bunny_hood", "Bunny Hood"),
        ])
}

fn starting_songs() -> Setting {
    Setting::multi(37, "starting_songs", "starting", "Starting songs")
        .tip("Songs you know from the start. You still need an Ocarina to play them.")
        .opts(&[
            ("zeldas_lullaby", "Zelda's Lullaby"),
            ("eponas_song", "Epona's Song"),
            ("sarias_song", "Saria's Song"),
            ("suns_song", "Sun's Song"),
            ("song_of_time", "Song of Time"),
            ("song_of_storms", "Song of Storms"),
            ("minuet_of_forest", "Minuet of Forest"),
            ("bolero_of_fire", "Bolero of Fire"),
            ("serenade_of_water", "Serenade of Water"),
            ("requiem_of_spirit", "Requiem of Spirit"),
            ("nocturne_of_shadow", "Nocturne of Shadow"),
            ("prelude_of_light", "Prelude of Light"),
        ])
}

fn difficulty() -> Vec<Setting> {
    use crate::difficulty as d;
    vec![
        Setting::number(d::HEALTH_NUM, d::HEALTH, "difficulty", "Enemy Health", d::NORMAL, d::HEALTH_RANGE.0, d::HEALTH_RANGE.1)
            .multiplier(d::STAT_STEP, d::NORMAL)
            .min_label("Insta-Kill")
            .tip("Enemy and boss health, from 0.5x to 5x. Insta-Kill sets every enemy and boss to 1 health."),
        Setting::number(d::DAMAGE_NUM, d::DAMAGE, "difficulty", "Enemy Damage", d::NORMAL, d::STAT_RANGE.0, d::STAT_RANGE.1)
            .multiplier(d::STAT_STEP, d::NORMAL)
            .tip("How hard enemies hit, including grabs, from 0.5x to 5x. Untested in game."),
        Setting::choice(d::HURT_NUM, d::HURT, "difficulty", "Damage Link Takes", "normal")
            .opt("normal", "Normal", "Usual damage.")
            .opt("double", "Double", "Twice the damage.")
            .opt("quadruple", "Quadruple", "Four times the damage.")
            .opt("one_hit", "One-Hit Kills", "Any hit kills. A bottled fairy still saves you.")
            .opt("god", "God Mode", "No damage or knockback from hits, grabs or falls.")
            .tip("How much damage Link takes. God Mode prevents all damage and knockback. Stacks with Enemy Damage."),
        Setting::number(d::SPEED_NUM, d::SPEED, "difficulty", "Enemy Speed", d::NORMAL, d::SPEED_RANGE.0, d::SPEED_RANGE.1)
            .multiplier(d::SPEED_STEP, d::NORMAL)
            .tip("How fast most enemies move and attack, from 0.75x to 2x. Bosses and minibosses keep their usual speed. Untested in game."),
        Setting::toggle(d::REGEN_NUM, d::REGEN, "difficulty", "Enemy Health Regen", false)
            .tip("Enemies heal if you stop hitting them."),
        Setting::toggle(d::BACKUP_NUM, d::BACKUP, "difficulty", "Enemy Backup", false)
            .tip("An enemy you fight too long calls in one weaker helper."),
        Setting::toggle(d::NO_HEARTS_NUM, d::NO_HEARTS, "difficulty", "No Heart Drops", false)
            .tip("Enemies, pots and grass never drop hearts."),
        Setting::toggle(d::NO_FAIRIES_NUM, d::NO_FAIRIES, "difficulty", "No Gossip Fairies", false)
            .tip("Gossip stones don't give fairies."),
        Setting::toggle(d::NO_AMMO_NUM, d::NO_AMMO, "difficulty", "Limited Ammo", false)
            .tip("Enemies, pots and grass never drop ammo, including Deku Sticks, Deku Nuts and Bombchus. Boss fights still drop ammo. Untested in game."),
        Setting::toggle(d::LOSE_HEART_NUM, d::LOSE_HEART, "difficulty", "Lose Heart on Death", false)
            .tip("Each game over costs a heart container, down to three."),
        Setting::toggle(d::NO_BOTTLES_NUM, d::NO_BOTTLES, "difficulty", "No Bottles in Combat", false)
            .tip("Bottles stay shut during battles and boss fights: potions, milk, fish, bugs, Blue Fire, Poes, Ruto's Letter and fairies you let out by hand. Catching things and bottled fairies that revive you still work. Needs Battle Music on."),
        Setting::toggle(d::NO_TARGET_NUM, d::NO_TARGET, "difficulty", "No Z-Targeting", false)
            .tip("You can't lock on to enemies."),
        Setting::toggle(d::NO_DUPES_NUM, d::NO_DUPES, "difficulty", "No Duplicate Bottle Items", false)
            .tip("Two bottles can't hold the same thing."),
        Setting::number(d::MORE_NUM, d::MORE, "difficulty", "More Enemies", d::NORMAL, d::MORE_RANGE.0, d::MORE_RANGE.1)
            .multiplier(d::MORE_STEP, d::NORMAL)
            .tip("More enemies in each area, up to 10x, including special encounters and enemies hiding in pots and grass. Towns and boss rooms stay unchanged. With Random Enemies, extras are also randomized. Untested in game."),
        Setting::toggle(d::RESPAWN_NUM, d::RESPAWN, "difficulty", "Fast Enemy Respawn", false)
            .tip("Beaten enemies come back when you leave a room and return."),
        Setting::toggle(d::MINIBOSSES_NUM, d::MINIBOSSES, "difficulty", "Minibosses in Boss Fights", false)
            .tip("A Stalfos or Dinolfos joins some boss fights. Only tested with Gohma and Phantom Ganon."),
        Setting::toggle(d::MINIONS_NUM, d::MINIONS, "difficulty", "Minions in Boss Fights", false)
            .tip("Bosses bring Keese, Biris or Baby Dodongos into the fight. Untested in game."),
        Setting::toggle(d::GATES_NUM, d::GATES, "difficulty", "Enemy Gates", false)
            .tip("Barriers block narrow paths until you beat their guards. Off with shuffled entrances."),
        Setting::toggle(d::CUCCO_NUM, d::CUCCO, "difficulty", "Short-Tempered Cuccos", false)
            .tip("Hit any Cucco once and the whole flock attacks."),
        Setting::toggle(d::BOWLING_NUM, d::BOWLING, "difficulty", "Unbreakable Bombchu Bowling Grass", false)
            .tip("Bombchu Bowling grass can't be broken."),
        Setting::toggle(d::TALON_NUM, d::TALON, "difficulty", "Harder Talon's Cucco Game", false)
            .tip("Talon's cucco game has more cuccos and only 20 seconds."),
        Setting::toggle(d::FIREBALLS_NUM, d::FIREBALLS, "difficulty", "Fireball Storms", false)
            .tip("Fireballs rain down in parts of Hyrule Field, the desert, Death Mountain Trail and the castle garden."),
        Setting::toggle(d::SPAWN_COMBO_NUM, d::SPAWN_COMBO, "difficulty", "Enemy Spawn Combo", false)
            .tip("Hold both sticks in and press D-pad Down to spawn a random enemy, or Up for the same kind again."),
        Setting::toggle(d::VOLVAGIA_NUM, d::VOLVAGIA, "difficulty", "Volvagia Roams Hyrule Field", false)
            .tip("As an adult, Volvagia roams Hyrule Field and drops a Purple Rupee when beaten. She returns each visit until defeated in the Fire Temple. Untested in game."),
        Setting::toggle(d::MEGA_LIKE_NUM, d::MEGA_LIKE, "difficulty", "Shield-Storage Like Likes", false)
            .tip("Friendly Like Likes near the Deku Tree store your shield for a shieldless run. Beat one to get your shield back. Untested in game."),
        Setting::toggle(d::FUSES_NUM, d::FUSES, "difficulty", "Random Fuses", false)
            .tip("Bombs, Bombchus and lit Deku Sticks get random fuse times."),
        Setting::choice(d::timers::NUM, d::timers::SETTING, "difficulty", "Shorter Timers", "off")
            .tip("Timed switches and torches give you less time.")
            .opt("off", "Off", "Usual time.")
            .opt("three_quarters", "75%", "Three quarters of the usual time.")
            .opt("half", "50%", "Half the usual time."),
        Setting::choice(d::RANDOMIZER_NUM, d::RANDOMIZER, "difficulty", "Random Enemies", "off")
            .tip("Enemies across Hyrule are swapped for other enemies. The logic counts on items that can beat them in rooms that require a kill. Untested in game.")
            .opt("off", "Off", "Usual enemies.")
            .wire_code(0)
            .old_opt("ground", "Pure Random", "Every enemy is equally likely to appear.")
            .wire_code(1)
            .old_opt("any", "Any kind", "Walkers can also become fliers, and fliers walkers where there is floor below. Rooms that lock their doors or count their enemies, and places the logic needs, keep their enemies.")
            .wire_code(2)
            .old_opt("logic", "Any kind, with logic", "As Any kind, and Beamos may appear among the new enemies. Some rooms that open when their enemies are beaten get other enemies too.")
            .wire_code(3)
            .old_opt("all", "All kinds", "As Any kind, with logic, but every enemy that is safe to change does change.")
            .wire_code(4)
            .old_opt("every", "Every enemy", "The same as Pure Random.")
            .wire_code(5)
            .old_opt("even", "Even", "The same as Pure Random.")
            .wire_code(6)
            .opt("very_easy", "Very Easy", "Mostly weak enemies, with tough ones very rare.")
            .wire_code(12)
            .opt("easy", "Easy", "Weak enemies appear more often and tough ones are rare.")
            .wire_code(8)
            .opt("shuffle", "Shuffle", "Enemies trade places while keeping the same count of each enemy.")
            .wire_code(7)
            .opt("hard", "Hard", "Tough enemies appear more often than usual.")
            .wire_code(10)
            .opt("very_hard", "Very Hard", "Mostly tough enemies, with weak ones very rare.")
            .wire_code(11)
            .opt("random", "Pure Random", "Every enemy is equally likely to appear.")
            .wire_code(9),
        crate::enemy_rando::data::SOULS.iter().fold(
            Setting::multi(d::GROUPS_NUM, d::GROUPS, "difficulty", "Allowed Enemies")
                .tip("Which enemies can appear with Random Enemies, More Enemies or Enemy Gates."),
            |s: Setting, &(id, label, tip): &(&str, &str, &str)| s.opt(id, label, tip),
        )
        .all_ticked(),
        Setting::toggle(d::MINIBOSSES_ANYWHERE_NUM, d::MINIBOSSES_ANYWHERE, "difficulty", "Minibosses Anywhere", false)
            .tip("Minibosses can trade places with regular enemies. When off, minibosses only swap with other minibosses. Untested in game.")
            .when_not(d::RANDOMIZER, "off"),
        Setting::toggle(d::RANDOM_SIZES_NUM, d::RANDOM_SIZES, "difficulty", "Random Enemy Sizes", false)
            .tip("Enemies appear in five sizes from tiny to giant. Smaller enemies are faster and bigger ones are tougher. Untested in game."),
        Setting::toggle(d::FAIRY_HELPS_NUM, d::FAIRY_HELPS, "difficulty", "Fairies Heal Enemies", false)
            .tip("Using a fairy heals every awake enemy and boss too."),
        Setting::toggle(d::ONE_HIT_NUM, d::ONE_HIT, "difficulty", "One-hit bosses", false)
            .tip("For testing. Every boss has 1 health, so one hit wins the fight."),
    ]
}

pub fn build() -> Schema {
    let mut s: Vec<Setting> = vec![
        Setting::choice(1, "logic_rules", "world", "Logic", "glitchless")
            .tag(Tag::Core)
            .tip("How strictly the generator guarantees that the seed can be finished.")
            .opt("glitchless", "Glitchless", "Every item is reachable without glitches.")
            .opt("no_logic", "No logic", "Items are placed freely and the seed may be impossible."),
        Setting::toggle(crate::slice::no_logic::GUARD_NUM, crate::slice::no_logic::GUARD, "world", "Ensure no locked-out items", false)
            .tip("With No Logic, a fill that puts an item behind itself is rolled again: the Song of Storms in a Song of Storms grotto, the last Strength upgrade behind a silver boulder, Epona's Song at a cow that needs it, and every other item whose own spot needs it under the normal logic.")
            .when("logic_rules", "no_logic")
            .disabled_as(Value::Bool(false)),
        Setting::toggle(crate::dungeon_blockages::NUM, crate::dungeon_blockages::SETTING, "world", crate::dungeon_blockages::LABEL, false).tip(crate::dungeon_blockages::TIP),
        Setting::toggle(crate::winter::NUM, crate::winter::SETTING, "world", crate::winter::LABEL, false).tip(crate::winter::TIP),
    ];
    s.push(
        Setting::choice(2, "starting_age", "world", "Starting age", "child")
            .tag(Tag::Core)
            .tip("Which Link you control at the start.")
            .opt("child", "Child", "Start as a child in Kokiri Forest.")
            .opt("adult", "Adult", "Start as an adult in the Temple of Time with the Master Sword. Closed - Classic needs the Stones and the Song of Time when Dungeon Rewards are shuffled. Otherwise the closed choices need only the Song of Time. Cannot be used with Door of Time Closed - Vanilla. On an adult start, Kokiri Forest is open. With Master Sword Shuffle on, an adult start has no sword until you find it. Untested in game.")
            .opt("random", "Random", "The seed picks child or adult. On an adult start, Closed - Classic needs the Stones and the Song of Time when Dungeon Rewards are shuffled. Otherwise the closed choices need only the Song of Time. On an adult start, Kokiri Forest is open. With Master Sword Shuffle on, an adult start has no sword until you find it. Untested in game."),
    );
    s.push(
        Setting::choice(3, "open_forest", "world", "Kokiri Forest", "closed")
            .when_not("starting_age", "adult")
            .disabled_as(super::model::Value::s("open"))
            .tip("Whether the way out of the forest and into the Deku Tree is blocked. Skip Zelda Meeting needs the forest open, since its story state skips the Deku Tree quest past Mido; with Skip Zelda Meeting on, Closed is locked out.")
            .opt("open", "Open", "Nothing blocks the forest or the Deku Tree.")
            .opt("closed", "Closed", "The forest and the Deku Tree stay closed until the story opens them."),
    );
    s.push(
        Setting::toggle(crate::open_world::zelda::SKIP_NUM, crate::open_world::zelda::SKIP, "world", "Skip Zelda Meeting", false)
            .dep("open_forest", super::model::Cond::Is(super::model::Value::s("open")))
            .disabled_as(super::model::Value::Bool(false))
            .tip("Start after the castle visit. You get Zelda's and Impa's items right away, and the Kakariko gate is open. Needs Kokiri Forest set to Open."),
    );
    s.push(
        Setting::toggle(crate::spawn::NUM, crate::spawn::SETTING, "world", crate::spawn::LABEL, false)
            .dep("open_forest", super::model::Cond::Is(super::model::Value::s("open")))
            .dep(crate::qol::NAVI, super::model::Cond::Is(super::model::Value::s("everywhere")))
            .disabled_as(super::model::Value::Bool(false))
            .tip(crate::spawn::TIP),
    );
    s.push(
        // Skip Zelda Meeting opens the gate whatever this says (Gates::read); a dep cannot name it,
        // since a setting may only depend on one listed before it.
        Setting::choice(4, "open_kakariko", "world", "Kakariko Gate", "closed")
            .tip("Whether the Kakariko gate to Death Mountain starts open.")
            .opt("open", "Open", "Open from the start. The castle visit is unchanged.")
            .opt("closed", "Closed", "Opens when you show Zelda's Letter to the guard."),
    );
    s.push(
        // On by default: the egg was always shuffled with the NPC rewards before this setting.
        Setting::toggle(crate::open_world::zelda::EGG_NUM, crate::open_world::zelda::EGG, "shuffle", "Shuffle Weird Egg", true)
            .dep(crate::open_world::zelda::SKIP, super::model::Cond::Is(super::model::Value::Bool(false)))
            .disabled_as(super::model::Value::Bool(false))
            .when("shuffle_rewards", "supported")
            .tip("The Weird Egg can be anywhere, and Malon gives a random item. You still need the egg's cucco to wake Talon. Not available with Skip Zelda Meeting."),
    );
    s.push(
        Setting::toggle(5, "open_door_of_time", "world", "Open Door of Time", false)
            .legacy()
            .tip("Start with the Door of Time already open, so the Ocarina and the Song of Time are not needed to reach the Master Sword. The Door of Time quest is left alone, so Zelda's escape and the Song of Time stay checks. The adult pedestal works before the Forest Sage in every seed, with or without this setting."),
    );
    s.push(
        Setting::choice(6, "zora_fountain", "world", "Zora's Fountain", "closed")
            .tip("Whether King Zora blocks the way to Zora's Fountain.")
            .opt("closed", "Closed", "King Zora must be moved with Ruto's Letter.")
            .opt("adult", "Open as adult", "King Zora is gone once you are an adult.")
            .opt("open", "Open", "King Zora never blocks the way. Ruto's Letter is replaced by an empty Bottle."),
    );
    s.push(
        Setting::choice(215, crate::open_world::WATERFALL, "world", "Sleeping Waterfall", "closed")
            .tip("Whether the waterfall in front of Zora's Domain starts open.")
            .opt("closed", "Closed", "Play Zelda's Lullaby at the waterfall to open it.")
            .opt("open", "Open", "The waterfall is open from the start."),
    );
    s.push(
        Setting::toggle(75, "jabu_open", "world", "Jabu Jabu's Belly open", false)
            .tip("Jabu Jabu opens his mouth without a fish, so no fish and no bottle are needed to enter Jabu Jabu's Belly. King Zora still has to be moved first unless Zora's Fountain is open."),
    );
    s.push(
        // Always on (user rule 2026-11-26): legacy, so every string reads it as on.
        Setting::toggle(76, "time_always_passes", "world", "Time always passes", true)
            .wire_as(Value::Bool(false))
            .legacy()
            .tip("The day and night clock runs from the start instead of waiting for Kaepora in Hyrule Field and Impa's send off, so night can be reached before meeting Zelda."),
    );
    s.push(
        Setting::toggle(77, "early_beds", "world", "Beds before Zelda", false)
            .tip("Beds let you sleep until morning or night before you meet Zelda.")
            .when_on("time_always_passes"),
    );
    s.push(
        // A settings string with no value here reads as off: the releases before the setting had no
        // traps. The two nightlies that had it hidden and on wrote no value either, so their seeds
        // now come out with the junk their traps had replaced.
        Setting::toggle(crate::frost::NUM, crate::frost::SETTING, "shuffle", "Ice Traps", false)
            .tip("Some junk items become Ice Traps that look like key items and freeze Link. The trap chests in the Spirit Temple, Gerudo Training Ground and Ganon's Castle become normal chests."),
    );
    s.push(
        Setting::number(crate::frost::COUNT_NUM, crate::frost::COUNT, "shuffle", "Number of Ice Traps", crate::frost::DEFAULT, 1, crate::frost::MAX)
            .wire_as(Value::Int(crate::frost::MAX))
            .tip("How many junk items become Ice Traps.")
            .when_on(crate::frost::SETTING),
    );
    s.push(
        Setting::choice(crate::bombchu_bag::NUM, crate::bombchu_bag::SETTING, "shuffle", "Bombchu Bag", "off")
            .wire_as(Value::s("one"))
            .tip("Whether Bombchus need their own bag.")
            .opt("off", "None", "Bombchus use your Bomb Bag, as in the original game.")
            .opt("one", "One Bag", "Adds a Bombchu Bag that holds 40 Bombchus. Bombchus found before it turn into rupees."),
    );
    s.push(
        Setting::toggle(crate::chu_drops::NUM, crate::chu_drops::SETTING, "shuffle", "Bombchu drops", true)
            .tip("Pots, grass, crates, small rocks and trees can drop Bombchus."),
    );
    s.push(
        Setting::toggle(crate::slice::skull_day::NUM, crate::slice::skull_day::SETTING, "world", "Skulltulas by day", false)
            .tip("Night-only Gold Skulltulas are out at any time."),
    );
    s.push(
        Setting::choice(7, "gerudo_fortress", "world", "Gerudo Fortress", "normal")
            .tip("How many carpenters must be rescued to open the Fortress.")
            .opt("normal", "Rescue all four", "Free all four carpenters.")
            .opt("fast", "Rescue one", "Tested in game. Three carpenters start free. The guard gives the Membership Card check when the last carpenter is rescued: the card itself, or a random item when the Membership Card is shuffled.")
            .opt("open", "Open", "Tested in game. Start with the Gerudo Membership Card and the bridge built. The Membership Card check is still in the game and randomized. It triggers when you interact with your first jail cell."),
    );
    s.push(
        where_checks(
            Setting::choice(8, "shuffle_chests", "shuffle", "Chests", "all")
                .tag(Tag::Core)
                .tip("Which treasure chests hold random items, including the chests only the remake has."),
        ),
    );
    s.push(
        where_checks(
            Setting::choice(9, "shuffle_pots", "shuffle", "Pots", "off")
                .tip("Pots, including flying pots, can hold random items. An item you don't pick up is gone for good, so save first. Untested in game."),
        ),
    );
    s.push(
        where_checks(
            Setting::choice(10, "shuffle_crates", "shuffle", "Crates", "off")
                .tip("Crates can hold random items. An item you don't pick up is gone for good, so save first. Untested in game."),
        ),
    );
    s.push(
        // Old settings strings carry no value here and always shuffled both, so they read as on.
        Setting::toggle(crate::slice::pick::OCARINAS_NUM, crate::slice::pick::OCARINAS, "shuffle", "Ocarina Shuffle", false)
            .wire_as(Value::Bool(true))
            .tip("Put both Ocarinas in the item pool: Saria's gift and the one Zelda drops in the moat. Needs NPC rewards shuffled."),
    );
    s.push(
        Setting::toggle(crate::slice::pick::SWORD_NUM, crate::slice::pick::SWORD, "shuffle", "Kokiri Sword Shuffle", false)
            .wire_as(Value::Bool(true))
            .tip("Put the Kokiri Sword in the item pool. Needs overworld chests shuffled."),
    );
    s.push(
        Setting::toggle(67, crate::pot_slice::plan::HIVES, "shuffle", "Beehives", false)
            .tip("The seven beehives in Kakariko's covered hole can hold random items. An item you don't pick up is gone for good, so save first. Untested in game."),
    );
    s.push(
        where_checks(
            Setting::choice(86, "shuffle_rocks", "shuffle", "Small Rocks", "off")
                .tip("Small rocks can hold random items. Child and adult rocks are separate. An item you don't pick up is gone for good, so save first. Untested in game."),
        ),
    );
    s.push(
        where_checks(
            Setting::choice(87, "shuffle_grass", "shuffle", "Grass", "off")
                .tip("Grass can hold random items. An item you don't pick up is gone for good, so save first. Untested in game."),
        ),
    );
    s.push(
        Setting::choice(11, "shuffle_scrubs", "shuffle", "Business Scrubs", "off")
            .tip("Whether Business Scrub sales hold random items, and what they cost.")
            .opt("off", "Vanilla", "Only the three scrubs that give one-time items are shuffled.")
            .opt("low", "Affordable", "Every scrub sells its item for 10 rupees.")
            .opt("regular", "Expensive", "Scrubs keep their original prices.")
            .opt("random", "Random prices", "Each scrub gets a random price."),
    );
    s.push(
        Setting::choice(12, "shuffle_freestanding_items", "shuffle", "Freestanding items", "off")
            .tip("Which items lying on the ground hold random items. Rupees, hearts, heart pieces, the two shields, the other world pickups the game ships except the Gold Skulltula Token and Fire Arrows, and every key item whose pickup pack is built can be placed there. A spot that exists once per age only takes items that do no harm when found twice, such as rupees, hearts, ammo and gear that a second copy does not change.")
            .opt("off", "Off", "Only Pieces of Heart are shuffled.")
            .opt("pieces", "Only Pieces of Heart", "Heart pieces on the ground and the three heart piece chests are shuffled. Rupees and recovery hearts on the ground stay as they are.")
            .opt("all", "All Items", "Heart pieces, rupees and recovery hearts on the ground are all shuffled, also the 98 rupees and hearts that only the remake has, whose logic region comes from the nearest known checks.")
            .opt("dungeons", "Dungeons", "Pieces of Heart, and every freestanding item inside dungeons, are shuffled.")
            .opt("overworld", "Overworld", "Pieces of Heart, and every freestanding item outside dungeons, are shuffled."),
    );
    s.push(
        Setting::list(13, "disabled_locations", "shuffle", "Excluded locations", 500)
            .tag(Tag::Core)
            .tip("Checks you drag here only hold junk."),
    );
    s.push(key_places(
        Setting::choice(14, "shuffle_smallkeys", "keys", "Small Keys", "dungeon")
            .tag(Tag::Core)
            .tip("Where Small Keys can appear. When they can leave their own dungeon, each dungeon's keys have their own color."),
    ));
    s.push(key_places(
        Setting::choice(15, "shuffle_bosskeys", "keys", "Boss Keys", "dungeon")
            .tag(Tag::Core)
            .tip("Where dungeon Boss Keys can appear. When they can leave their own dungeon, the gem in each Boss Key has its dungeon's color."),
    ));
    s.push(
        Setting::choice(16, "shuffle_mapcompass", "keys", "Maps and Compasses", "dungeon")
            .tip("Where Dungeon Maps and Compasses can appear.")
            .opt("remove", "Removed", "Maps and Compasses are removed and their effects are always on.")
            .opt("startwith", "Start with them", "You begin with every Map and Compass.")
            .opt("vanilla", "Vanilla spot", "They stay in their original locations.")
            .opt("dungeon", "Own dungeon", "They appear in their own dungeon.")
            .opt("regional", "Same region", "They appear in their dungeon or a nearby area.")
            .opt("overworld", "Overworld only", "They appear outside of dungeons.")
            .opt("any_dungeon", "Any dungeon", "They appear in any dungeon.")
            .opt("keysanity", "Anywhere", "They can appear anywhere in the world."),
    );
    s.push(
        Setting::choice(17, "shuffle_hideoutkeys", "keys", "Thieves' Hideout keys", "vanilla")
            .tag(Tag::Niche)
            .tip("Where the Small Keys of the Thieves' Hideout can appear.")
            .opt("vanilla", "Vanilla spot", "Each key stays with its carpenter.")
            .opt("regional", "Same region", "The keys appear in the Fortress region.")
            .opt("overworld", "Overworld only", "The keys appear outside of dungeons.")
            .opt("any_dungeon", "Any dungeon", "The keys appear in any dungeon.")
            .opt("keysanity", "Anywhere", "The keys can appear anywhere in the world."),
    );
    s.extend(ganon_key());
    s.extend(bridge());
    s.extend(crate::medal_gate::settings());
    s.extend(crate::qol::settings());
    s.extend(crate::door_gate::settings());
    s.extend(crate::nocturne_gate::settings());
    s.extend(crate::prelude_gate::settings());
    s.extend(crate::pot_slice::strict::settings());
    s.push(
        Setting::toggle(30, crate::ganon_trials::SKIP, "goal", "Skip Ganon's Trials", false)
            .tip("The barrier in Ganon's Castle starts dispelled, so the tower is open without clearing any of the six trials. The trial rooms stay open and their chests and pots can still be checked. Experimental."),
    );
    s.push(
        Setting::toggle(crate::ganon_trials::RANDOM_NUM, crate::ganon_trials::RANDOM, "goal", "Random Ganon's Trials count", false)
            .tip("The seed picks how many of the six trials you need to clear, from 0 to 6. The seed's report shows the number.")
            .when_off(crate::ganon_trials::SKIP),
    );
    s.push(
        Setting::toggle(crate::first_pickups::NUM, crate::first_pickups::SETTING, "world", "Skip first pickup text", false)
            .tip("No \"You got X!\" box the first time you pick up rupees, hearts, ammo and the like."),
    );
    s.push(
        Setting::toggle(crate::area_intros::NUM, crate::area_intros::SETTING, "world", "Skip area intros", false)
            .tip("Skip the scene that shows off an area the first time you enter it."),
    );
    s.push(
        Setting::number(31, "trials", "goal", "Ganon's Trials", 6, 0, 6)
            .tip("How many of the six trials in Ganon's Castle must be cleared. Any of the six count: below 6, the barrier is dispelled once that many trials are cleared, whichever they are.")
            .when_off(crate::ganon_trials::SKIP),
    );
    s.push(
        Setting::toggle(32, "triforce_hunt", "goal", "Triforce Hunt", false)
            .tag(Tag::Core)
            .tip("Finish by collecting Triforce pieces instead of defeating Ganon."),
    );
    s.push(
        Setting::number(33, "triforce_count_per_world", "goal", "Triforce pieces in the pool", 30, 1, crate::triforce::MAX_SETTING)
            .tip("How many Triforce pieces are placed in the world, spread evenly from early to late.")
            .when_on("triforce_hunt")
            .needs_text("Win Condition as Triforce Hunt"),
    );
    s.push(
        Setting::number(34, "triforce_goal_per_world", "goal", "Triforce pieces needed", 20, 1, crate::triforce::MAX_SETTING)
            .tip("How many Triforce pieces you must collect. It cannot exceed the number in the pool.")
            .when_on("triforce_hunt")
            .needs_text("Win Condition as Triforce Hunt")
            .max_by("triforce_count_per_world"),
    );
    s.push(
        Setting::toggle(crate::triforce::GANON_NUM, crate::triforce::GANON_SETTING, "goal", "Also requires beating Ganon", false)
            .tip("Collecting the needed pieces does not end the game: the last needed piece gives Ganon's Boss Key instead (or, with Ganon's Boss Key on LACS - Triforce Pieces, Zelda gives it), and you win by defeating Ganon. Experimental.")
            .when_on("triforce_hunt")
            .needs_text("Win Condition as Triforce Hunt"),
    );
    s.push(
        Setting::number(35, "starting_hearts", "starting", "Starting hearts", 3, 1, 20)
            .tip("How many hearts you begin with. Values other than 3 adjust the shuffled heart items to compensate. Starting with 20 hearts requires all heart rewards to be shuffled, including boss Heart Containers. Enable One time scrub sales, Treasure Chest Game reward, and Zora's River frog bug game Heart Piece. Freestanding Pieces of Heart are already shuffled even when Freestanding items is Off."),
    );
    s.push(
        Setting::choice(156, "heart_pool", "starting", "Heart pool adjustment", "random")
            .tip("How to compensate for starting with more or fewer than 3 hearts. Pieces are always adjusted in groups of four. If the preferred type runs out, the other type is used. Generation fails if the shuffled pool cannot cover the adjustment.")
            .opt("random", "Random", "Choose a seeded mix of pieces and containers.")
            .opt("pieces", "Pieces of Heart", "Prefer pieces, then use containers if necessary.")
            .opt("containers", "Heart Containers", "Prefer containers, then use pieces if necessary.")
            .dep("starting_hearts", super::model::Cond::IsNot(Value::Int(3))),
    );
    s.push(
        Setting::choice(38, "shuffle_rewards", "shuffle", "Story and NPC rewards", "supported")
            .wire_as(Value::s("off"))
            .tip("Whether the items that NPCs, minigames, Great Fairies and story scenes hand out are shuffled. This is on by default. The Spiritual Stones and Medallions from the bosses and Rauru stay in place unless Dungeon Rewards is also set. Songs have their own setting.")
            .opt("off", "Vanilla", "These rewards keep their original items.")
            .opt("supported", "Supported rewards", "The rewards whose event the tool can edit."),
    );
    s.push(
        Setting::toggle(51, "shuffle_rewards_extra", "shuffle", "More NPC rewards", true)
            .wire_as(Value::Bool(false))
            .disabled_as(Value::Bool(false))
            .tip("Also shuffle the rewards that need bigger event edits: the 20 token Skulltula reward, Biggoron and Medigoron.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        // Was a toggle: the choice order keeps old strings reading off as vanilla and on as anywhere.
        Setting::choice(74, "shuffle_dungeon_rewards", "shuffle", "Dungeon Rewards", "vanilla")
            .disabled_as(Value::s("vanilla"))
            .tip("Where the three Spiritual Stones and six Medallions that the bosses and Rauru hand out can be found.")
            .opt("vanilla", "Vanilla", "Every boss and Rauru give their usual Stone or Medallion.")
            .opt("anywhere", "Anywhere", "The Stones and Medallions can be anywhere, and the bosses and Rauru can give any item.")
            .opt("dungeons", "End of dungeons", "The Stones and Medallions are shuffled among the bosses and Rauru only: each of them gives one random Stone or Medallion.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(171, "adult_trade_shuffle", "shuffle", "Adult trade quest checks", false)
            .tip("The ten adult trade items can be anywhere, and each trade gives a random item. Press A on the trade slot to switch between the trade items you hold.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(65, "shuffle_cows", "shuffle", "Link's House and Gerudo Valley cows", false)
            .tip("The cow in Link's House and the cow in Gerudo Valley each give one extra shuffled item the first time their milk scene starts, with or without a bottle. The milk stays vanilla and stays repeatable. The other cows have their own setting.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(66, "shuffle_cows_other", "shuffle", "Other cows", false)
            .tip("The six other cows each give one extra shuffled item the first time their milk scene starts, with or without a bottle: the Gerudo Fortress cow, the Death Mountain Trail and Hyrule Field grotto cows, the cow behind Impa's house and the two Lon Lon Ranch stable cows. The five ordinary cows become actor classes of their own. The milk stays vanilla and stays repeatable. Experimental.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(93, crate::flow_extra::frogs::SONGS_SETTING, "shuffle", "Zora's River frog songs", false)
            .tip("The frogs in Zora's River give one shuffled item the first time you play each of Zelda's Lullaby, Epona's Song, Saria's Song, the Sun's Song and the Song of Time to them, in place of the rupees. The separately mapped ZR Frogs Ocarina Game reward is a check of its own.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(94, crate::flow_extra::frogs::BUG_SETTING, "shuffle", "Zora's River frog bug game Heart Piece", false)
            .tip("The first win of the frogs' bug game gives a random item in place of the Piece of Heart.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(90, crate::slice::silver::SETTING, "shuffle", "Silver rupees", false)
            .tip("The silver rupees of five rooms become items: the Forest and Light Trials in Ganon's Castle, the Ice Cavern push block room, the Bottom of the Well basement and the Gerudo Training Ground slopes room. Each room has five Silver Rupee items that are found in chests anywhere, and the room opens when you have found all five. The spots where the silver rupees hung hold other rupees. Needs Chests shuffled, because the Silver Rupee items are only found in chests. Needs Return with Navi, because the Well basement door stays shut from inside until the fifth item. Experimental.")
            .when_not("shuffle_chests", "off")
            .when_not(crate::qol::NAVI, "off"),
    );
    s.push(
        crate::boss_souls::CHOICES
            .iter()
            .fold(Setting::choice(crate::boss_souls::NUM, crate::boss_souls::SETTING, "shuffle", "Shuffle Boss Souls", "off").tip(crate::boss_souls::TIP), |s: Setting, c: &(&str, &str, &str)| s.opt(c.0, c.1, c.2))
            .when_not(crate::qol::NAVI, "off"),
    );
    s.push(Setting::toggle(crate::boss_souls::GANON_NUM, crate::boss_souls::GANON_SETTING, "shuffle", "Shuffle Ganondorf's Soul", false).tip(crate::boss_souls::GANON_TIP));
    s.push(Setting::toggle(crate::enemy_souls::NUM, crate::enemy_souls::SETTING, "shuffle", "Shuffle Enemy Souls", false).tip(crate::enemy_souls::TIP).when_not(crate::qol::NAVI, "off"));
    s.push(
        Setting::choice(crate::enemy_souls::MODE_NUM, crate::enemy_souls::MODE_SETTING, "shuffle", "Enemy Soul Grouping", crate::enemy_souls::MODE_ENEMIES)
            .tip(crate::enemy_souls::MODE_TIP)
            .opt(crate::enemy_souls::MODE_ENEMIES, "By Enemy (39)", "One soul for each of the 39 enemy groups.")
            .opt(crate::enemy_souls::MODE_REGIONAL, "By Region (32)", "One soul for all enemies in each dungeon or overworld area.")
            .dep(crate::enemy_souls::SETTING, super::model::Cond::Is(Value::Bool(true))),
    );
    s.push(
        Setting::number(crate::enemy_souls::START_NUM, crate::enemy_souls::START_SETTING, "shuffle", "Starting Enemy Souls", 0, 0, crate::enemy_souls::souls::SOULS.len() as i64)
            .tip(crate::enemy_souls::START_TIP)
            .dep(crate::enemy_souls::SETTING, super::model::Cond::Is(Value::Bool(true))),
    );
    s.push(
        Setting::toggle(46, crate::flow_extra::potion::SETTING, "shuffle", "Market Potion Shop bottle and Red Potion", false)
            .tip("The Market Potion Shop's free bottle and Red Potion hold random items. Go as a child, by day, after meeting Zelda, carrying an empty bottle.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(crate::flow_extra::GERUDO_CARD_NUM, crate::flow_extra::GERUDO_CARD, "shuffle", "Gerudo Membership Card", true)
            .tip("Put the Gerudo Membership Card in the item pool. The guard gives a random item instead.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(54, "shuffle_scrubs_a", "shuffle", "One time scrub sales", false)
            .tip("Also shuffle the Business Scrubs that already sell one item once: the Death Mountain Crater heart scrub and the Lost Woods stick and nut bag scrubs. The price stays and the sale text still names the old item.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::choice(crate::flow_extra::MERCHANTS, "shuffle_merchants", "shuffle", "Shuffle Merchants", "off")
            .tip("Whether the merchants sell a random item. Medigoron is the only one of All But Beans that is built; the Bean Merchant needs Skip Planting Beans.")
            .opt("off", "Off", "Medigoron and the Bean Merchant sell their usual items.")
            .opt("beans", "Bean Merchant Only", "The Bean Merchant sells a random item, when Skip Planting Beans is on.")
            .opt("no_beans", "All But Beans", "Medigoron sells a random item.")
            .opt("all", "All", "Medigoron, and the Bean Merchant when Skip Planting Beans is on, sell a random item."),
    );
    s.push(
        Setting::choice(crate::scrub_prices::NUM, crate::scrub_prices::SETTING, "shuffle", "Scrubs Prices", "vanilla")
            .tip("What the shuffled scrubs charge.")
            .opt("vanilla", "Vanilla", "The scrub's original price.")
            .opt("cheap", "Cheap Balanced", "0 to 95 rupees, favoring low prices.")
            .opt("fixed", "Fixed", "One price for every shuffled scrub.")
            .opt("wallet", "Set By Wallet", "Each scrub price gets a wallet by the weights set under it. Only the scrubs with a single sale. Scrubs with a menu keep their price. Untested in game."),
    );
    s.push(
        Setting::choice(crate::merchant_prices::NUM, crate::merchant_prices::SETTING, "shuffle", "Merchant Prices", "vanilla")
            .tip("What the shuffled merchants charge.")
            .opt("vanilla", "Vanilla", "The merchant's usual price.")
            .opt("cheap", "Cheap Balanced", "0 to 95 rupees, favoring low prices.")
            .opt("fixed", "Fixed", "One price for every shuffled merchant.")
            .opt("wallet", "Set By Wallet", "Each merchant price gets a wallet by the weights set under it. Untested in game."),
    );
    s.push(
        Setting::number(crate::merchant_prices::FIXED_NUM, crate::merchant_prices::FIXED, "shuffle", "Merchant Fixed Price", 10, 0, 99)
            .tip("What every shuffled merchant charges when Merchant Prices is Fixed.")
            .when(crate::merchant_prices::SETTING, "fixed"),
    );
    s.push(
        Setting::choice(crate::fairy_prices::NUM, crate::fairy_prices::SETTING, "shuffle", "Great Fairy Prices", "vanilla")
            .tip("What the six Great Fairies ask as an offering before they grant their reward.")
            .opt("vanilla", "Vanilla", "The fairy's usual offering: 25, 50, 100, 200, 300 or 500 rupees.")
            .opt("cheap", "Cheap Balanced", "0 to 95 rupees, favoring low prices.")
            .opt("fixed", "Fixed", "One price for every Great Fairy.")
            .opt("wallet", "Set By Wallet", "Each Great Fairy price gets a wallet by the weights set under it. Untested in game."),
    );
    s.push(
        Setting::number(crate::fairy_prices::FIXED_NUM, crate::fairy_prices::FIXED, "shuffle", "Great Fairy Fixed Price", 10, 0, 99)
            .tip("What every Great Fairy asks when Great Fairy Prices is Fixed.")
            .when(crate::fairy_prices::SETTING, "fixed"),
    );
    s.push(
        Setting::toggle(crate::prize_text::NUM, crate::prize_text::SETTING, "world", "Honest NPC Rewards", false)
            .tip("Minigame hosts and NPCs say a mystery item until the reward is earned, then name what you get."),
    );
    s.push(
        Setting::toggle(crate::prize_text::REVEAL_NUM, crate::prize_text::REVEAL, "world", "NPCs Reveal Shuffled Rewards", false)
            .tip("Minigame hosts, NPCs and signs name their shuffled item before you earn it, and Talon's and the Potion Shop's counters show it.")
            .when_on(crate::prize_text::SETTING),
    );
    s.push(
        Setting::toggle(crate::scrub_prices::HINT_NUM, crate::scrub_prices::HINT, "world", "Scrub Hint Text", false)
            .tip("Shuffled scrubs say what they really sell, not Mystery Item."),
    );
    s.push(
        Setting::number(crate::scrub_prices::FIXED_NUM, crate::scrub_prices::FIXED, "shuffle", "Scrubs Fixed Price", 10, 0, 99)
            .tip("What every shuffled scrub costs when Scrubs Prices is Fixed.")
            .when(crate::scrub_prices::SETTING, "fixed"),
    );
    s.push(
        Setting::toggle(56, "shuffle_scrubs_b", "shuffle", "Menu scrubs as one time sales", false)
            .tip("Every Business Scrub with a shop menu sells one random item once.")
            .when("shuffle_rewards", "supported"),
    );
    s.push(
        Setting::toggle(39, "shuffle_boss_hearts", "shuffle", "Boss Heart Containers", true)
            .wire_as(Value::Bool(false))
            .tip("Whether the Heart Containers that bosses leave behind join the item pool. The random item appears where the heart would, after the boss falls."),
    );
    s.push(
        Setting::choice(40, "shuffle_songs", "shuffle", "Songs", "off")
            .tip("Shuffle the songs taught by NPCs and Sheik. Scarecrow's Song stays where it is.")
            .opt("off", "Vanilla", "Each song comes from its usual teacher.")
            .opt("own", "Song locations", "Songs are shuffled among the song teachers.")
            .opt("anywhere", "Anywhere", "Songs can be anywhere, and teachers can give any item."),
    );
    s.push(
        Setting::toggle(104, crate::song_models::SETTING, "shuffle", "Harp colour by song", true)
            .tip("Song items show Sheik's harp in the song's colour, so you can tell them apart.")
            .when("shuffle_songs", "anywhere"),
    );
    s.push(
        Setting::toggle(41, "gossip_hints", "world", "Gossip stone hints", false)
            .tip("Gossip Stones tell you which areas you need, which hold nothing useful, and where some items are. No Mask of Truth needed."),
    );
    s.push(
        Setting::multi(80, crate::npc_hints::SETTING, "world", "Character hints")
            .tip("Picked characters tell you where an item is or what a reward will be.")
            .opt("altar", "Temple of Time altar", "Tells where each Medallion is.")
            .opt("dampe_diary", "Dampé's diary", "Tells where the Hookshot is.")
            .opt("skulltulas", "House of Skulltula", "Names the reward for each token count.")
            .opt("frogs", "Zora's River frogs", "Names the rewards for the bug game and the Song of Storms.")
            .opt("great_fairies", "Great Fairies", "Each Great Fairy names what she will give you.")
            .opt("sheik", "Sheik", "In the Temple of Time, tells where the Light Arrows are.")
            .opt("malon", "Malon", "Tells where the Weird Egg is, if she isn't the one who gives it.")
            .opt("mido", "Mido", "Tells where the Kokiri Sword is.")
            .opt("saria", "Saria", "In Sacred Forest Meadow, tells where Magic is."),
    );
    s.push(
        Setting::toggle(42, "faster_chests", "world", "Faster item pickups", false)
            .tip("Shorter chest and item-get scenes. Big chests open like small ones."),
    );
    s.push(
        Setting::toggle(141, crate::qol::blocks::SETTING, "world", "Faster sliding blocks", false)
            .tip("Blocks and Goron statues slide twice as fast."),
    );
    s.push(
        Setting::toggle(45, crate::chest_size::SETTING, "world", "Chest size matches contents", false)
            .tip("Big chests hold important items, small chests hold the rest."),
    );
    s.push(
        Setting::toggle(44, "skip_intro", "world", "Skip the opening cutscenes", true)
            .tip("Skip the opening movie and the wake-up scene."),
    );
    s.push(
        Setting::choice(43, "start_reward", "starting", "Start with a reward", "off")
            .tip("Start with one random Spiritual Stone or Medallion. Its usual copy still exists.")
            .opt("off", "No reward", "None.")
            .opt("stone", "A Spiritual Stone", "A Spiritual Stone.")
            .opt("medal", "A Medallion", "A Medallion.")
            .opt("any", "Either", "Either one."),
    );
    s.push(
        Setting::choice(crate::slice::skulls::NUM, crate::slice::skulls::SETTING, "shuffle", "Gold Skulltulas", "off")
            .tip("Whether Gold Skulltulas drop random items and their tokens join the item pool. A skulltula can drop items that the game has a pickup for and key items whose pickup pack is built, as a kit pickup that plays the get window. A killed skulltula stays gone only once its dropped item is picked up, and it comes back if the item is left behind.")
            .opt("off", "Off", "Every skulltula drops its token.")
            .opt(crate::slice::skulls::ALL, "Everywhere", "Every one of the 100 Gold Skulltulas drops a random item.")
            .opt(crate::slice::skulls::DUNGEONS, "Only Dungeons", "The Gold Skulltulas inside dungeons drop random items. The ones outside dungeons drop their tokens."),
    );
    s.push(
        Setting::choice(crate::bombchu_open::NUM, crate::bombchu_open::SETTING, "world", "Bombchu Bowling", "vanilla")
            .tip("When the Bombchu Bowling Alley in Castle Town opens. The Bombchu Shop is open from the start either way.")
            .opt("vanilla", "Vanilla", "Opens once Dodongo's Cavern is cleared, as in the original game.")
            .opt("bomb_bag", "Bomb Bag", "Opens once you have your first Bomb Bag, or the Bombchu Bag when the seed has one."),
    );
    s.push(
        Setting::toggle(57, "bombchus_in_logic", "world", "Bombchus in logic (experimental)", false)
            .tip("Experimental. Wherever the logic asks for Bombs, the Bombchu Bag counts too, so blast walls, switches, bosses and enemies that need Bombs can be expected with Bombchus and no Bomb Bag.")
    );
    s.push(
        Setting::choice(70, crate::qol::SKIP, "world", "Skippable cutscenes", "off")
            .tip("Lets you skip cutscenes that are normally locked.")
            .opt("off", "Vanilla", "Locked cutscenes stay locked.")
            .opt("story", "Opening and credits", "Also skip the opening and credits movies.")
            .opt("all", "All locks, fewer talks", "Unlock them all, and cut a few long talks."),
    );
    s.push(
        Setting::toggle(71, crate::qol::ANJU, "world", "Anju needs one cucco", false)
            .tip("Anju only needs one cucco in the pen."),
    );
    s.push(
        Setting::toggle(72, crate::qol::POE, "world", "Big poe bottle at the first big poe", false)
            .tip("The Ghost Shop owner in the Market gives the Bottle for the first big poe, where the game wants five. The golden reward after ten big poes is unchanged. The logic needs one big poe."),
    );
    s.push(
        Setting::choice(78, crate::qol::NAVI, "world", "Return with Navi", "everywhere")
            .wire_as(Value::s("off"))
            .tip("Call Navi with the D-pad to warp back to the dungeon entrance, Kokiri Forest as a child or the Temple of Time as an adult.")
            .opt("off", "Off", "Off.")
            .opt("dungeons", "Dungeons", "Back to the dungeon entrance.")
            .opt("everywhere", "Dungeons and overworld", "Also Kokiri Forest as a child, or the Temple of Time as an adult."),
    );
    s.push(
        Setting::choice(79, crate::qol::BUNNY, "world", "Bunny Hood effect", "off")
            .tip("The Bunny Hood makes Link faster, like in Majora's Mask.")
            .opt("off", "No effect", "No effect.")
            .opt("speed", "Faster running", "Run 1.5x faster.")
            .opt("jump", "Faster running and longer jumps", "Run faster and jump further."),
    );
    s.push(
        Setting::toggle(81, crate::open_world::EPONA, "world", "Skip Epona's race", true)
            .tip("Learning Epona's Song is enough to own Epona, with no ranch visit and no race against Ingo. The first time adult Link plays the song where a horse can be ridden, Epona is registered as his horse and comes, and the Epona quest is marked complete. The logic counts Epona's Song as Epona when this is on, and needs Ingo's race at the ranch when it is off. Experimental."),
    );
    s.push(
        Setting::toggle(82, crate::open_world::MASKS, "world", "Skip the mask trading quest", false)
            .tip("Every mask can be borrowed as soon as the Happy Mask Shop opens."),
    );
    s.push(
        Setting::toggle(83, crate::open_world::BEANS, "world", "Magic beans planted", false)
            .tip("Every magic bean patch starts planted, like the OoTR option Plant Magic Beans, so the adult bean platforms are there from the start. The Magic Bean leaves the item pool, and the bean salesman in Zora's River has one sale left, for 60 rupees, holding a random item when NPC rewards are shuffled. Experimental."),
    );
    s.push(
        Setting::toggle(84, crate::open_world::BRIDGE, "world", "Gerudo Valley bridge repaired", false)
            .tip("Opens the way to Gerudo Fortress: the broken bridge in Gerudo Valley is repaired from the start, so adult Link can cross without Epona or the Longshot. The carpenters in the Thieves' Hideout are not rescued, so the guards, the rescue and the Gerudo Membership Card stay as they are. Experimental."),
    );
    s.push(
        Setting::choice(73, crate::slice::treasure::SETTING, "shuffle", "Treasure Chest Game", crate::slice::treasure::OFF)
            .tip("What the Treasure Chest Game can hold.")
            .opt(crate::slice::treasure::OFF, "Off", "The game keeps its usual keys, rupees and Piece of Heart.")
            .opt(crate::slice::treasure::REWARD, "Reward only", "The final Piece of Heart holds a random item. Only the first win gives it.")
            .opt(crate::slice::treasure::KEYS, "Keys and chests", "The six keys are shuffled and each one opens one more door for good. Your first paid game, the ten room chests and the reward hold random items. Keys are not placed at Gold Skulltulas. A key in a pot, crate, rock, grass or beehive is lost if you do not pick it up, so save first. Untested in game."),
    );
    s.extend(crate::shops::plan::settings());
    s.extend(crate::skull_repeat::settings());
    s.extend(crate::key_rings::settings());
    s.push(
        Setting::choice(85, "shuffle_entrances", "shuffle", "Entrances", "off")
            .tip("Which doors and transitions lead somewhere else. Entrances are coupled, so the way back always returns you to the door you came in by. Experimental. Only Off and Dungeons work in this build.")
            .opt("off", "Vanilla", "Every entrance leads where it always does.")
            .opt("dungeons", "Dungeons", "The eleven dungeon doors lead to other dungeons: Deku Tree, Dodongo's Cavern, Jabu Jabu's Belly, Bottom of the Well, Ice Cavern, Gerudo Training Ground and the Forest, Fire, Water, Shadow and Spirit Temples. A blue warp returns you to the door you came in by. Ganon's Castle, boss rooms and warp songs stay. Experimental.")
            .opt("overworld", "Overworld", "The area to area transitions of the overworld lead to other areas. Not built yet, a seed with this is refused.")
            .opt("everything", "Everything", "Dungeons, overworld transitions and later interiors and grottos, each kept in its own pool. Not built yet, a seed with this is refused."),
    );
    s.push(
        Setting::toggle(crate::deku_bridge::NUM, crate::deku_bridge::KEY, "world", "Deku Tree bridge never breaks", false)
            .wire_as(Value::Bool(false))
            .tip("The Deku Tree's wooden bridge never breaks."),
    );
    s.push(
        Setting::toggle(crate::debug_names::NUM, crate::debug_names::SETTING, "world", "Show location names", false)
            .tip("After each item get, show the name of the location it came from. For checking location data."),
    );
    s.push(starting_items());
    s.push(starting_songs());
    s.extend(difficulty());
    s.push(
        Setting::toggle(crate::master_sword::NUM, crate::master_sword::SETTING, "shuffle", "Master Sword Shuffle", false)
            .tip("The Master Sword is somewhere in the world. Pulling the pedestal as a child gives a random item and still sends you through time. With Master Sword Shuffle on, an adult has no sword until you find it, also on an adult start. Until the adult has the Master Sword or the Biggoron Sword, the logic only expects fights the Megaton Hammer, Bombs, Bow or Din's Fire can win. Only the Master Sword can finish Ganon. Untested in game."),
    );
    s.push(
        Setting::toggle(crate::child_wallet::NUM, crate::child_wallet::SETTING, "shuffle", "Shuffle Child Wallet", false)
            .tip("You start with no wallet and cannot hold rupees. The first wallet you find is the child wallet (200 rupees), then the Adult's and Giant's Wallets. Untested in game."),
    );
    s.push(
        Setting::toggle(crate::sot_swap::NUM, crate::sot_swap::SETTING, "world", "Song of Time Age Swap", false)
            .tip("Once you have traveled through time at the Master Sword pedestal, play the Song of Time away from a Song of Time block to swap ages. You keep only the swords you have found: an adult without the Master Sword holds no sword, and a child without the Kokiri Sword holds none. You stay where you are, though the other age's map can put you in a wall or in the air. Doesn't work in Gerudo's Fortress, the Haunted Wasteland or boss rooms."),
    );
    s.push(
        Setting::choice(crate::boss_shuffle::NUM, crate::boss_shuffle::SETTING, "world", "Boss Shuffle", crate::boss_shuffle::OFF)
            .opt(crate::boss_shuffle::OFF, "Off", "Each boss door leads to its own boss.")
            .opt(crate::boss_shuffle::AGE, "Age Restricted", "Child dungeons lead to child bosses, adult dungeons to adult bosses.")
            .opt(crate::boss_shuffle::FULL, "Full", "Any boss door can lead to any boss.")
            .tip("Each dungeon's boss door leads to another dungeon's boss. The blue warp and Navi's warp take you back to the dungeon you came from."),
    );
    s.push(
        Setting::toggle(crate::grotto_shuffle::NUM, crate::grotto_shuffle::SETTING, "world", "Grotto Shuffle", false)
            .tip("Each grotto hole leads into a different grotto. Leaving a grotto takes you back up the hole you came in by. Child-only and adult-only grottos only swap with others of the same age. Untested in game."),
    );
    s.extend(crate::progression_places::settings());
    s.extend(crate::wallet_prices::settings());
    s.push(Setting::toggle(crate::full_wallet::NUM, crate::full_wallet::SETTING, "world", "Full Wallets", false).tip("Wallets start full, and every wallet upgrade comes full."));
    s.push(Setting::toggle(crate::arrow_gimmicks::BLUE_NUM, crate::arrow_gimmicks::BLUE, "world", "Blue Fire Arrows", false).tip("Ice Arrows melt red ice like Blue Fire, in the Ice Cavern, on King Zora and in the Ganon's Castle water trial. The logic counts on it, so Ice Arrows may be needed to progress. Experimental."));
    s.push(Setting::toggle(crate::arrow_gimmicks::SUN_NUM, crate::arrow_gimmicks::SUN, "world", "Sunlight Arrows", false).tip("A Light Arrow lights a sun switch like sunlight from the Mirror Shield, in the Spirit Temple and the Ganon's Castle spirit trial. The logic counts on it, so Light Arrows may be needed to progress. Experimental."));
    s.push(Setting::toggle(crate::enhanced_camera::NUM, crate::enhanced_camera::SETTING, "world", "Enhanced Camera", false).tip(crate::enhanced_camera::TIP));
    s.push(where_checks(Setting::choice(crate::enemy_insanity::plan::NUM, crate::enemy_insanity::plan::SETTING, "shuffle", "Shuffle Enemy Items", "off").tip(crate::enemy_insanity::plan::TIP)));
    s.sort_by_key(|x| x.num);
    Schema {
        version: SCHEMA_VERSION,
        groups: vec![
            group("world", "World", "How open the world is and who you start as."),
            group("shuffle", "Shuffles", "Which kinds of checks hold random items."),
            group("keys", "Keys", "Where dungeon keys and maps can appear."),
            group("goal", "Goals", "What you need to do to finish the game."),
            group("starting", "Starting items", "What you begin the game with."),
            group("difficulty", "Difficulty", "How hard enemies are and how much help you get."),
        ],
        settings: s,
    }
}

#[cfg(test)]
mod tests {
    use super::super::schema;
    use super::*;

    #[test]
    fn starting_age_option_tips_explain_closed_classic_on_an_adult_start_and_say_untested() {
        let s: &Setting = schema().get("starting_age").unwrap();
        let ids: Vec<&str> = s.choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["child", "adult", "random"]);
        assert_eq!(s.choices[0].tip, "Start as a child in Kokiri Forest.");
        let adult: &str = s.choices[1].tip.as_str();
        let random: &str = s.choices[2].tip.as_str();
        assert!(adult.starts_with("Start as an adult in the Temple of Time with the Master Sword."), "{adult}");
        assert!(adult.contains("Cannot be used with Door of Time Closed - Vanilla."), "{adult}");
        assert!(random.starts_with("The seed picks child or adult."), "{random}");
        for t in [adult, random] {
            assert!(t.contains("Closed - Classic"), "{t}");
            assert!(t.contains("Dungeon Rewards"), "{t}");
            assert!(t.contains("shuffled"), "{t}");
            assert!(t.contains("only the Song of Time"), "{t}");
            assert!(!t.contains("a closed Door of Time needs only the Song of Time"), "{t}");
            assert!(t.contains("On an adult start, Kokiri Forest is open."), "{t}");
            assert!(t.ends_with("Untested in game."), "{t}");
            assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
        }
    }

    #[test]
    fn door_of_time_option_tips_stay_as_they_were() {
        let s: &Setting = schema().get("door_of_time_condition").unwrap();
        let tips: Vec<(&str, &str)> = s.choices.iter().map(|c| (c.id.as_str(), c.tip.as_str())).collect();
        let want: Vec<(&str, &str)> = vec![
            ("vanilla", "Defeat King Dodongo and Barinade."),
            ("stones", "Hold all three Spiritual Stones, as in the original game. Zelda's escape waits for the Stones too."),
            ("song", "Only the Song of Time is needed. Zelda's escape still waits for King Dodongo and Barinade."),
            ("open", "The Door of Time is open from the start."),
        ];
        assert_eq!(tips, want);
    }

    #[test]
    fn starting_age_and_door_tips_have_no_semicolon_or_em_dash() {
        for id in ["starting_age", "door_of_time_condition"] {
            let s: &Setting = schema().get(id).unwrap();
            let all: Vec<&str> = std::iter::once(s.tip.as_str()).chain(s.choices.iter().map(|c| c.tip.as_str())).collect();
            assert!(all.len() > 3, "{id}");
            for t in all {
                assert!(!t.contains(';') && !t.contains('\u{2014}'), "{id}: {t}");
            }
        }
    }

    fn says_no_sword_on_an_adult_start(id: &str, t: &str) {
        assert!(t.contains("Master Sword Shuffle"), "{id}: {t}");
        assert!(t.to_lowercase().contains("no sword"), "{id}: {t}");
        assert!(t.ends_with("Untested in game."), "{id}: {t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{id}: {t}");
    }

    #[test]
    fn starting_age_adult_and_random_tips_say_master_sword_shuffle_leaves_no_sword() {
        let s: &Setting = schema().get("starting_age").unwrap();
        says_no_sword_on_an_adult_start("adult", s.choices[1].tip.as_str());
        says_no_sword_on_an_adult_start("random", s.choices[2].tip.as_str());
    }

    #[test]
    fn master_sword_shuffle_tip_says_an_adult_start_has_no_sword() {
        let s: &Setting = schema().get(crate::master_sword::SETTING).unwrap();
        let t: &str = s.tip.as_str();
        says_no_sword_on_an_adult_start("shuffle_master_sword", t);
        assert!(t.to_lowercase().contains("adult start"), "{t}");
        assert!(t.contains("Biggoron Sword"), "{t}");
    }

    #[test]
    fn the_menu_scrub_tip_covers_every_menu_scrub_without_names_or_prices() {
        let s: &Setting = schema().get("shuffle_scrubs_b").unwrap();
        assert!(!s.tip.contains("Lost Woods") && !s.tip.contains("Jabu"), "{}", s.tip);
        assert!(!s.tip.contains("rupees") && !s.tip.contains("20") && !s.tip.contains("30"), "{}", s.tip);
    }

    #[test]
    fn no_bottles_in_combat_tip_notes_catching_fairy_revives_and_battle_music() {
        let s: &Setting = schema().get(crate::difficulty::NO_BOTTLES).unwrap();
        let t: &str = s.tip.as_str();
        for w in ["potions", "milk", "fish", "bugs", "Blue Fire", "Poes", "Ruto's Letter", "let out by hand"] {
            assert!(t.contains(w), "{w}: {t}");
        }
        assert!(t.contains("Catching things"), "{t}");
        assert!(t.contains("bottled fairies that revive you still work"), "{t}");
        assert!(t.contains("Needs Battle Music on."), "{t}");
        assert!(!t.contains("Untested in game."), "{t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
    }

    #[test]
    fn no_ammo_drops_tip_notes_baba_bombchus_and_puzzle_supplies() {
        let s: &Setting = schema().get(crate::difficulty::NO_AMMO).unwrap();
        let t: &str = s.tip.as_str();
        assert!(t.contains("Deku Sticks"), "{t}");
        assert!(t.contains("Bombchus"), "{t}");
        assert!(t.contains("Boss fights"), "{t}");
        assert!(t.contains("Untested in game."), "{t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
    }

    #[test]
    fn more_enemies_tip_notes_special_encounters_and_has_no_banned_punctuation() {
        let s: &Setting = schema().get(crate::difficulty::MORE).unwrap();
        let t: &str = s.tip.as_str();
        assert!(t.contains("special encounters"), "{t}");
        assert!(t.contains("10x"), "{t}");
        assert!(t.contains("Untested in game."), "{t}");
        assert!(!t.contains(';') && !t.contains('\u{2014}'), "{t}");
    }
}
