# Contributing to OOTRR

Thanks for helping. OOTRR is a randomizer for the Ocarina of Time Switch 2 remake. It reads the game files you extracted yourself and writes a mod folder. This page is the short version of how we work. If something here is unclear, ask in the OOTRR Discord before you start.

## Ground rules

- **No game data in the repo.** No game files, keys, dumps, extracted textures, saves or anything derived from them. The shipped tool never decrypts anything and never touches keys. Identifiers (flag names, actor names, hashes) are fine.
- **License.** The project is GPL-3.0-or-later (releases up to 0.4.0 were MIT). Code you contribute is under the GPL. Credits for ported work stay in `NOTICE`.
- **One concern per pull request.** Small, focused changes are reviewed fast. Base your branch on `nightly` and open the pull request against `nightly`. Merged work ships in the next nightly build, and `nightly` is merged into `main` for each release.
- **Maintainers decide releases.** Tags and releases are made by the owner. Do not push tags.
- **No new crate without asking first.** The only dependency is `ruzstd`.

## Build and test

```
cargo build --release
cargo test
```

`cargo test` builds with the `test` profile: our code at opt level 1, the dependencies at opt level 3, and line numbers as the only debug information, so the slow seed and game file tests run several times faster than plain debug and a rebuild stays quick. CI runs `cargo test --profile ci`, a release build without LTO. Use `cargo test -p ootrr-devtools` for DevTools. Avoid `cargo test --release`, it compiles with LTO and one codegen unit and takes minutes before the first test runs.

Seed pins live in `data/pins/*.json`, one file per pin test (`old_seeds`, `rewards_off_and_stones`, `beehives`, `story_chest_upgrades`). A change that moves the item pool moves them. When that is intended, run the pin tests with `OOTRR_UPDATE_PINS=1` set, check that only the pins you expected changed, and commit the json. Two branches that both move a pin conflict only in that file: take either side and run the update again after the merge.

A test that loops over many independent cases (every catalog pack, every combination) runs on one thread. Split it with the `parts!` macro from `lib.rs`: write a function that takes a part number and checks only the cases whose index matches, and let `parts!` make one test per part.

Many tests read the extracted game. Set `OOTRR_ROMFS` to your extracted game folder (the one with Pack, Banc, Event and System) so they run. Without it they skip. A few tracker tests read `OOTRR_TEST_ROMFS` and `OOTRR_TEST_SAVES`. The release build must have no warnings.

The game-file tests of the big feature groups (`flow_extra` with the giver matrix, `giver_test`, `difficulty`, `boss_souls`, `pickup_pack`, `key_colors`, `scrubs_b`, `qol`, `colors`, `sfx`, `ocarina_hold`, `open_world`, `pot_slice`, `horde`) take minutes, so they skip by default and only the common tests run. Set `OOTRR_TESTS=all` to run everything, or `OOTRR_TESTS=giver_test,difficulty` to run only the groups you touched. Their tests that need no game files always run. To put a new feature group behind the switch, add its top module name to `HEAVY` in `randomizer/game/src/test_romfs.rs`. Run with `OOTRR_TESTS=all` before you open a PR that touches one of them.

Never run `ootrr` with no arguments. It starts the local web server and may open a browser. Use a subcommand. The usage list is in `randomizer/cli/src/main.rs`.

## Layout

- `randomizer/game`: reading and writing the game's files and tables (byml, sarc, zs, msbt, bfevfl, bfres, textures, the RomFS reader, size tables, flags, the location catalog, saves). Nothing in it knows about seeds or settings.
- `randomizer/logic`: the logic engine (rules, world, search, fill, spoiler). It depends on `game` only for errors and the random generator.
- `randomizer/cosmetics`: music, sound effect and colour randomizers.
- `randomizer/core`: the generator and every feature that turns a seed into edits. It re-exports the three crates above, so `crate::byml` and `ootrr_core::byml` keep working.
- `randomizer/cli`: the `ootrr` command line tool
- `web`: the local web page and the tracker. Everything that is the page lives here, the randomizer lives in `randomizer/`
- `data/`: location catalogs, logic data (`data/logic`: one file per dungeon in `World`, and one file per overworld area in `World/Overworld`, loaded in the order listed in `randomizer/core/src/slice/world_files.rs`), flag names (`data/flags.json`), start presets
- `tools/audit.py`: the check that no game data slipped into the repo. Run it before a release.
- `tools/test-tool/`: the in-game test tool, a Longshot script mod for developers (see below and its README). It is never built into a seed or a release.
- `tools/repath_patch.py`: rewrites a patch made before the move to `randomizer/` and `web/` so it applies to the new paths (`python tools/repath_patch.py old.patch new.patch`). Hunks for the old `data/logic/World/Overworld.json` need moving by hand into its area file.
- `packaging/`: installers
- `site/`: the browser build of the app (see `site/README.md`)
- `archipelago/`: the Archipelago world and client (see `archipelago/README.md`)
- `tutorial/`: the player tutorial

## Adding a feature

- A rule about which item may sit at which spot goes in `randomizer/core/src/slice/place_rules.rs`: write a function that answers for the spots it knows (Some) and passes on the rest (None), and add it to `RULES`. The first rule with an answer wins, so its place in the list matters.
- A file the build adds or edits after the chests goes in `randomizer/core/src/slice/stages.rs`: write a stage function that pushes its files, and add it to `STAGES`. Stages run in list order. If a stage needs something new from the build, add it to `Ctx`.
- Settings go in the feature's own module where it has one (see `shops/plan.rs`), and on an In Dev menu page.

## Enemy data (randomizer, extra enemies, custom gates)

Enemy randomizer (`enemy_randomizer`), extra enemies (`more_enemies`), and custom enemy gates (`enemy_gates`) all read the same three files in `data/`, validated against `data/schemas/*.schema.json` by `all_data_files_with_schemas_match_their_json_schemas` and `python tools/check_enemy_data.py`:

- **`data/enemy_kinds.json`** defines every enemy kind: whether it can be drawn into the random pool (`can_be_randomly_placed`) or placed by hand/plando (`can_be_hand_placed`, with `cannot_be_placed_reason` when false), its `anchors` (`floor`, `wall`, `ceiling`, `air`, `water_surface`, `underwater`), space `needs` (`clear_radius`, `headroom`), `enters_voids` / `enters_water`, `max_per_room`, rank weights (`data/enemy_mode_weights.json`), and its logic kill helper (`can_kill`).
- **`data/enemy_placements.json`** lists both vanilla enemy spots (`source: "vanilla"`) and added spots (`source: "extra"`). Toggle `can_be_swapped` (with `cannot_be_swapped_reason` when false) to control whether a spot can be randomized, and `spot` to control what fits there.
- **`data/gates.json`** maps each kill-room or custom gate to the placements it watches and the exact logic locations/exits it `opens` (`null` until traced). Only gates with `guards_can_be_swapped: true` and traced `opens` have their guards randomized, and `randomizer/core/src/slice/enemy_rules.rs` automatically adds each chosen guard's `can_kill` helper to those logic rules so a seed cannot soft-lock.

Common edits:

- **Tweaking placement rules:** Edit `enemy_kinds.json` or `enemy_placements.json` and run `check_enemy_data.py` plus `cargo test -p ootrr-core --lib -- enemy_rando::data enemy_rando::plan`.
- **Adding a custom (non-vanilla) enemy kind:** Name it `Enemy_C_<CamelCase>` (keeping the `Enemy_` prefix), add an entry to `enemy_kinds.json` with `source: "custom"`, `base: "<vanilla_kind>"`, and a `can_kill` helper from `data/logic/`. Build its cloned pack in `randomizer/core/src/custom_enemies/<name>.rs` using `custom_enemies/pack.rs`, and wire it into `custom_enemies/mod.rs` (vanilla actor packs are never modified in-place).
- **Managing extra enemies (`more_enemies`):** Curated placements live in `data/enemy_placements.json` with `source: "extra"` and `setting: "more_enemies"` (set `always: true` for guaranteed encounters and `behavior` for special wiring handled in `enemy_rando::write::write_extras`). Pre-baked extra-enemy fills live in `data/enemy_extras/{0..9}.tsv.zs`, generated with `ootrr gen-extra-enemies` or authored in DevTools / Enemy Manager.
- **Adding or managing custom enemy gates (`enemy_gates`):** Gate barrier geometry lives in `randomizer/core/src/difficulty/gates.rs`, while each gate's logic entry (`extra/gate_<id>`) and guard spots (`extra/gate/<id>/<index>`) live in `data/gates.json` and `data/enemy_placements.json` with `source: "extra"` and `setting: "enemy_gates"`. Trace `opens` and flip `guards_can_be_swapped: true` to let Enemy Randomizer swap that gate's guards safely under logic.

## Code style

1. No comments of any kind. No `//`, `///`, `//!` or `/* */`. Explanations go in the pull request.
2. snake_case for variables, parameters, functions and modules. CamelCase types and SCREAMING_SNAKE constants.
3. Short locals. Use `p` for a path, `f` for a file, `b` for bytes, `d` for data, `n` for a count, `k` and `v` for key and value, `i` and `j` for indexes, `out` for a result being built.
4. Short aliases on imports, such as `use std::path::{Path as P, PathBuf as PB}`.
5. Explicit type annotations on local bindings, such as `let n: usize = v.len()`. Skip them for closures and long iterator chains.
6. One concern per file. Small modules. No `utils` or `helpers` dumping ground.
7. Public names stay stable. Never rename vendored or generated code.
8. `unsafe` is forbidden.
9. Fallible functions return `Res<T>` from `error`. `unwrap` and `expect` are for tests only.
10. Tests sit in a `#[cfg(test)] mod tests` block at the bottom of the file they cover.
11. In prose, docs, commit messages and chat: no em-dashes and no semicolons.

## Settings

- Every new setting defaults to the old behaviour. With it off, seed files and spoilers must stay byte identical to `nightly`. Show that in your pull request with a few seeds per mode (default, chests, pots and crates and so on).
- Old settings strings must keep their meaning. The settings model has an optional baseline for this, see the commit that made story and NPC rewards on by default.
- Number your settings in a range the maintainer gives you, so two branches never collide.
- Write a short, plain tip for each setting, option and page field. See "Writing tooltips" below.
- Every new setting goes under the **In Dev** heading of the settings menu first, never straight onto the Randomizer or Gameplay pages. Add it to an In Dev page in `randomizer/core/src/settings/menu.rs` (an existing one, or a new page named after the feature with `heading: IN_DEV`). A maintainer moves it to its proper page once it is reviewed. This keeps the main pages to settings that are known to work. A setting with no place in the menu also lands under In Dev, on the Unsorted page, but the menu test still asks you to place it.

## Writing tooltips

Tooltips are for players, not for us. Keep them as short as the setting allows.

- Say what changes for the player, in a line or two. Talk to the player ("you").
- Leave out how it is built: flags, event flows, packs, AI graphs, "like the OoTR option" and so on. That goes in the pull request.
- For a choice, one short line per option: `Option - What it does.` with a blank line between options.
- Keep what the player must know: an item that can be lost ("save first"), a needed setting ("Needs Chests shuffled."), something that is not built yet.
- End with "Untested in game." when nobody has played it yet.
- No semicolons or em-dashes.

Too long: "Calling Navi with the D-pad asks whether to head back, like the original game restarting a saved file at the dungeon entrance, in Kokiri Forest or in the Temple of Time. Needs no item..."

Right: "Call Navi with the D-pad to warp back to the dungeon entrance, Kokiri Forest as a child or the Temple of Time as an adult."

## Writing patch notes

Patch notes are read as a list of changes. `CHANGELOG-0.9.0.md` is the model, and the hand-written `CHANGELOG-nightly-since-*.md` notes follow the same layout. The release workflow puts a line of links to the web version and the downloads above them, so don't add one yourself.

- Title: `# OOTRR <version> Patch Notes`, without a trailing `.0` (`OOTRR 0.9 Patch Notes`, `OOTRR 0.9.1 Patch Notes`).
- Then one `**Note:**` line for what players must do before updating, such as finishing current seeds or checking renamed locations. Leave it out when there is nothing.
- Then `## Added`, `## Changed` and `## Fixed`, in that order. Leave out an empty section. No other sections, apart from a closing `## Thanks`.
- One bullet per change: a short phrase that names it, with no full stop and no explanation of why or how. Indented sub-bullets only for the details of a big feature.
- Bold the changes most players will care about. Leave smaller ones plain.
- Under Fixed, name the bug that is gone ("Softlock in the Forest Temple Bow room"), not the new behaviour.
- Put what a player has to do in brackets after the bullet: "(regenerate older dungeon entrance shuffle seeds)".
- Use the in-game and in-app names. File names go in backticks. No commit hashes, PR numbers or build details.
- Credit contributors in the `## Thanks` section at the end, not in the bullets.

## Reading the game's files

The game can be a folder or a `.nup` or `.nx` package. A package is not unpacked first, so its path does not exist on disk and there is no list of files to keep up to date.

- Read the game only through `Romfs`: `read`, `read_opt`, `head`, `size`, `has`, `has_dir` and `list`. Never join a name to the game path. `Romfs` keeps its path private, and a test in `randomizer/game/src/files.rs` fails on build code that goes around it.
- `has` and `read_opt` say no only when the game really lacks the file. Pass every other error on with `?`. Never use `.ok()`, `.is_err()` or a fallback on a game read: it turns a failed read into a different mod with no error.
- When you change how the game is read, build the same seeds from a package and from a folder, each into its own empty mods folder, and check that the mods are identical. Give both the same `--cosmetic-seed`.

## Editing the game's files

- Use the existing writers (`bfevfl` flows, `ainb` graphs, `byml`, SARC packs, the resource size table). Edit only what you mean to change and check that the file still rewrites byte for byte.
- **Size table rule.** If a file inside a pack grows, grow the resource size table entry of that inner file too, not only the pack's entry. If you do not, the game crashes while loading. One mod has exactly one size table.
- Derive new files from the player's own game at build time. Never commit one.
- **Flow load rule.** An event that calls into a flow its event row does not load is cancelled in the game (the cow ocarina bug). After a flow edit, run `ootrr flow-loads <romfs_root> <mod_romfs_folder>` on the built mod. It lists the events of the mod that call flows their row does not load, and it should list none.

## Finding flags and state

The game keeps its state in named and unnamed save flags. To find the flag behind something:
1. Make two saves, one before and one after the thing happens.
2. `ootrr save-diff <a> <b> --flags data/flags.json` lists what changed.
3. `ootrr save-get <progress.sav> <name_or_hash>... --flags data/flags.json` reads values, and `save-set` and `save-unlock` make test saves.

Unnamed flags show as a hash such as `0xef10b80f` (the world clock in seconds).

## Testing in the game

- Longshot is what we test on. Put one randomizer mod at a time in its `mods` folder (a leading underscore disables a mod), because each mod carries its own size table.
- Keep test saves under the wallet cap, and place the player with `ootrr save-unlock ... --start Map/StartPos --romfs <game>`. Pick open field spots, not the chicken room in Lon Lon Ranch.
- Say in your pull request what you tested in the game and what you did not. Experimental features stay marked experimental until someone has played them.

### The in-game test tool

`tools/test-tool/` is a Longshot 4.0 script mod for testing a seed in the running game: warp to a spot or a boss door, change age where Link stands, read and set flags, give items, clear enemies, turn on heart protection. It changes no game files, and nothing in the build or the release workflows touches it: it only runs when a developer starts it with `Longshot.exe --profile <dir> mod run . --eval` from its folder. Its README lists the commands and how to call them.

AI agents (Claude Code and others) working in this repo:
- Use the tool only when the developer asks you to test in game. Don't start it or add it to a profile on your own.
- Never take screenshots (`mod shot`) or record clips unless asked. Read the game's state as text (`mod status`, `here()`, `flag()`).
- The developer moves Link: ask them to walk, open doors and talk. Warp or change the age only to set up a test, once they agree. Clearing enemies with `kill()` is fine.

## Pull request checklist

- Builds with no warnings and the full tests pass (say whether you ran the game tests)
- No comments in the code, style rules followed
- New settings default off, parity shown, old settings strings still parse
- Anything that grows a file in a pack grows its size table entry
- No game data, no saves, no generated files committed
- A line on what you tested in the game
