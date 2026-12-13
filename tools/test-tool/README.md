# OOTRR Test Tool

A Longshot script mod for testing in the running game: warp Link to a map or a spot, change his age where he
stands, read and write flags, grant items, list and kill nearby actors. It is a developer tool, not part of the
randomizer: it changes no game files, is never built into a seed or a release, and only runs when a developer starts
it with `mod run`.

It works with any seed or none, and with anything else loaded in the same profile.

## What you need

- Longshot **4.0 or newer** (the script-mod API, 0.1). Older Longshots don't run script mods.
- A profile with your game set up. Load the seed (or mods) you want to test in that profile as usual.

## Starting the game with the tool

Run these from this folder. `Longshot.exe` is the one under `<Longshot data>/versions/<version id>/`, and
`--profile` is the profile's folder under `<Longshot data>/profiles/`.

```
Longshot.exe --profile <profile dir> mod run . --eval
```

`mod run` starts the profile with this folder linked in as a mod (dev mode, the control bridge on) and reloads it
when a file in `src/` changes. `--eval` lets `mod eval` run code in it. The mod's log says
`ootrr test tool ready: help() lists the commands` once it has loaded.

For later runs without `mod run`, you can instead add it to a profile with `Longshot.exe --profile <dir> mod add .`
and grant its permissions when the launcher asks (or `mod allow local/ootrr-test-tool --grant ...`). `mod eval` still
needs a dev run.

Check the mod with `Longshot.exe mod check .` (`--types` runs the TypeScript checker too). `Longshot.exe mod types`
writes the API types into `types/` again after a Longshot update.

## Calling a command

Every command is a global function in the mod. Call it with `mod eval`, which runs the code in the mod and returns.
`mod eval` itself prints only `null`, so wrap a call in `q(...)`: it writes the answer to the mod's log, which
`mod log` reads.

```
Longshot.exe --profile <dir> mod eval "q(tp('hfrockschest'))"
Longshot.exe --profile <dir> mod log local/ootrr-test-tool --lines 3
```

Warps and age changes go through the game's own map change. Wait for them before the next step:

```
Longshot.exe --profile <dir> mod wait map --map HyruleField_Child --timeout 90
```

Every `mod` command finds the running game through its control pipe. If one says no game answers, pass the pipe that
the game's log printed at start (`control: on at \\.\pipe\longshot-mod-...`) with `--socket <pipe>`.

`mod status` prints the game's state on one line: map, position, facing, age, whether an event is playing, loading.

## Commands

| Command | What it does |
| --- | --- |
| `help()` | lists the commands |
| `tp(name)` | warps to a named spot (`SPOTS` in `src/main.ts`): the boss rooms (`deku`, `dodongo`, `jabu`, `forest`, `fire`, `water`, `shadow`, `spirit`) and `hfrockschest` |
| `door(name)` | warps to just outside a dungeon's boss door, facing it |
| `warp(map, x, y, z, yaw?)` | warps to a map and a position. A map name without `_Child`/`_Adult` uses Link's age |
| `go(map)` | warps to a map's first entrance |
| `pos(x, y, z, yaw?)` | moves Link within the current map |
| `age('child' \| 'adult', stay?)` | changes Link's age. With `stay` (the default), he is put back where he stood, in the other age's map. The two maps differ, so he can land in a wall: `pos` him out |
| `here()` | where Link stands: map, position, facing. Use it to add spots |
| `give(item, n?)` | grants an item by its actor name (`Item_Hookshot`, `Item_Sword_Kokiri`, `Item_BombBag_Small`). If a name answers nothing, try the chest name from `data/items.json` (`TBox_Shield_Deku` for the Deku Shield). Gear is given, not equipped: the player equips it on the gear screen |
| `keys()` | every temple's boss key |
| `flag(name)`, `setflag(name, value)` | reads or writes a game data flag |
| `exp(name)` | evaluates a flag expression (`..._Exp`). It reads the base game's list, so expressions the seed adds (`OOTRR_...`) are unknown to it |
| `step(quest)` | a quest's current step |
| `near(r?, prefix?)` | actors within `r` of Link, filtered by file name prefix (`near(6, 'Obj_')`) |
| `kill(r?)` | every enemy within `r` takes its life in damage. A boss in its intro takes no hit: call it again |
| `god(on?)` | heart protection: Link takes no damage until `god(false)` |
| `q(x, tag?)` | writes `x` to the mod log as `Q#<n> <tag> <value>` |

Longshot's control bridge also has commands of its own that need no mod: `mod teleport`, `mod age`, `mod press`,
`mod stick`, `mod sequence` (button input), `mod watch --flags ...` (flag changes as they come), `mod mem read`. See
`Longshot.exe mod --help`.

## Adding a spot

Stand where you want the spot, facing the way Link should face, and call `q(here())`. Copy its map, position and
yaw into `SPOTS` in `src/main.ts`. The game reloads the mod when you save the file. A map name can leave out its age
(`HyruleField`), and the spot then works for both ages.

## For AI agents using this tool

- **Use the tool only when the developer asks you to test in game.** Don't start it, or add it to a profile,
  on your own.

- **Never take screenshots (`mod shot`) or record clips unless the person you are working for asks for one.**
  Images cost far more than text. Read the game's state as text instead: `mod status`, `here()`, `flag()`,
  `near()`. If you can't tell something from text, ask the person what they see.
- Get answers through `q(...)` and `mod log`, since `mod eval` prints only `null`. The log can lag a line
  behind `mod eval`: tag every query (`q(flag('X'), 'X')`), read a few lines (`--lines 5`), and take the line with
  your tag. Never take the last line on trust: a stale answer looks like a real one.
- After a warp or an age change, wait with `mod wait map` (or `loading_end`) before the next command. A warp asked
  for during an event or a menu waits until Link is back in play.
- Ask before you warp or change the age while the person is playing.
- **Don't take full control of the game.** The person playing moves Link: ask them to walk somewhere, open
  a door or talk to someone, and let them do it. Use warps and age changes only to set up a test, and only once
  they agree. You may clear enemies with `kill()` to speed things up.

## Files

- `src/main.ts`: the mod, compiled by the game as it loads it.
- `mod.toml`: its id, permissions and the API features it uses (Longshot's `docs/modding/manifest.md`).
- `types/`: the API's types for your editor, written by `mod types` (not committed).
