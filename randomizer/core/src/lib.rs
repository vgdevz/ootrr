#[cfg(test)]
macro_rules! parts {
    ($run:ident, $($name:ident = $k:expr),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                $run($k)
            }
        )+
    };
}

pub use ootrr_game::{bfevfl, bfres, byml, catalog, catalog_json, chest_slot, dungeon_text, entrance_swap, entrances, error, files, flags, flags_build, flags_gen, flags_harvest, flags_keyed, flags_map, flags_names, flags_rel, flags_scan, fres, ips, items, json, modpack, msbt, murmur, placement, rng, romfs, rsizetable, sarc, save, tex, zs};
pub use ootrr_logic::{fill, logic_demo, logic_items, logic_json, logic_synth, logic_val, rule_ast, rules, search, spoiler, tier_chain, world};
pub use ootrr_cosmetics::{colors, cosmetic, hash_art, hud_icon, music_pack, music_places, sfx, silence, slink, title_logo};

pub mod ap;
pub mod ainb;
pub mod boss_heart;
pub mod boss_souls;
pub mod enemy_souls;
pub mod chest_size;
pub mod container;
pub mod cow_clone;
pub mod custom_enemies;
pub mod debug_names;
pub mod deku_bridge;
pub mod difficulty;
pub mod enemy_rando;
pub mod enhanced_camera;
pub mod flair;
pub mod always;
pub mod bombchu_bag;
pub mod bombchu_open;
pub mod bool_exp;
pub mod chu_drops;
pub mod door_fix;
pub mod door_gate;
pub mod water_gate;
pub mod lake_letter;
pub mod lake_tree_wall;
pub mod zr_front_wall;
pub mod crater_sheik;
pub mod child_temple_walls;
pub mod adult_deku_tree;
pub mod adult_well;
pub mod dungeon_blockages;
pub mod door_open;
pub mod dungeon_fixes;
pub mod dungeon_scenes;
pub mod dungeon_credit;
pub mod dungeon_grant;
pub mod key_log;
pub mod key_rings;
pub mod quest_events;
pub mod dungeon_packs;
pub mod enemy_insanity;
pub mod entr;
pub mod event_chests;
pub mod fast;
pub mod field_palette;
pub mod gerudo_card;
pub mod malon_song;
pub mod master_sword;
pub mod child_wallet;
pub mod ganon_door;
pub mod skull_dad;
pub mod skull_repeat;
pub mod flow_locations;
pub mod flow_extra;
pub mod flow_sim;
pub mod frost;
pub mod full_wallet;
pub mod hints;
pub mod intro_skip;
pub mod gift_keys;
pub mod giver_test;
pub mod item_window;
pub mod lacs_key;
pub mod medal_gate;
pub mod nocturne_gate;
pub mod prelude_gate;
pub mod npc_hints;
pub mod now_playing;
pub mod rainbow_bridge;
pub mod open_world;
pub mod ganon_trials;
pub mod pickup_pack;
pub mod pickup_persist;
pub mod pickup_tiers;
pub mod pot_slice;
pub mod pots;
pub mod pregrant;
pub mod qol;
pub mod race;
pub mod progression_places;
pub mod progressive;
pub mod no_bag_view;
pub mod required;
pub mod arrow_gimmicks;
pub mod bomb_lift;
pub mod bomb_pickup;
pub mod fairy_prices;
pub mod fire_gorons;
pub mod merchant_prices;
pub mod mod_merge;
pub mod mod_out;
pub mod bean_text;
pub mod prize_text;
pub mod sage_order;
pub mod scrub_prices;
pub mod wallet_prices;
pub mod scrubs_a;
pub mod scrubs_b;
pub mod settings;
pub mod shelf;
pub mod shops;
pub mod key_colors;
pub mod first_pickups;
pub mod area_intros;
pub mod short_get;
pub mod slice;
pub mod song_lessons;
pub mod song_models;
pub mod soul_model;
pub mod special;
pub mod start_defaults;
pub mod start_items;
pub mod start_reward;
pub mod start_age;
pub mod start_state;
pub mod starter_bags;
pub mod no_tutorials;
pub mod no_knockback;
pub mod note_chest;
pub mod ocarina_hold;
pub mod story_skip;
pub mod songs;
pub mod spawn;
pub mod sot_swap;
pub mod boss_kills;
pub mod boss_shuffle;
pub mod grotto_shuffle;
pub mod spots;
pub mod staging;
pub mod teleport;
pub mod teleport_dest;
pub mod teleport_flow;
pub mod teleport_merge;
pub mod teleport_sim;
pub mod teleport_start;
pub mod start_table;
pub mod static_compound;
pub mod water_temple_exit;
pub mod winter;
pub mod trap_rooms;
pub mod triforce;
pub mod green_rupees;
pub mod triforce_look;

pub const TITLE_ID: &str = "0400486024DEC000";

#[cfg(test)]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
