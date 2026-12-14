# Map Tab & CLI (`ootrr-devtools` / `ootrr-map`)

Interactive 3D WebGL viewer for every map's collision mesh, placed actors, OOTRR check annotations, mod diffs, actor links, and live game state, plus a headless CLI for geometry and placement queries.

## Top Ribbon Controls

Map controls live in a single top ribbon directly under the main tabs so switching tabs never shifts the layout:

- **Map ▾:** Searchable map selector (`_Child`, `_Adult`, dungeons, interiors).
- **Search input (`#q`):** Live filter matching actor name, game `Gyaml`, OOTRR check name, placed seed item, or hash (updates both pins and filter counts).
- **Checks ▾:** Global check finder across all maps (jumps straight to the right map and age).
- **Show ▾:** Toggle actor categories (17 sub-types grouped under Interesting, Land, Markers/Triggers, Effects/Walls, Props, with Interesting on by default) plus OOTRR data overlays (checks, reachable, collected, catalog filters).
- **View ▾:** Toggle enemy bounding boxes (`/api/boxes` from `RSDB/ActorInfo`), `*Area` trigger boxes, names and X-ray pins; then a "Collision" tick box (the collision mesh) with the surface classes under it (floor, steep slope, wall, ceiling, moves or switches, climbing, invisible wall, not known to stop Link, doesn't stop Link), greyed while Collision is off.
- Enemies are filtered only by the four origin boxes (vanilla, special, hand, generated) of the Enemies panel; they drive the map's enemy actors and the data dots alike.
- **Mods ▾:** Appears when one or more `--mod` folders are loaded, letting you toggle each mod diff (`+added`, `moved`, `renamed`, `edited`, `-removed`).
- **Audit ▾:** Runs cross-map checks: *What doesn't match up* (data vs placement mismatches) and *Checks in one version of a map* (`/api/versions`).
- **Notes:** Appears only when warnings or diagnostics exist for the loaded map.

## Viewport, Navigation & Multi-Select

- **Camera:** Orbit (left-drag rotate, right-drag / Shift-drag pan, wheel zoom) or Fly (`F` to toggle, `WASD`/`QE` move, `Shift` boost, `T` top-down, `R` reset).
- **Height Cutoff:** Ultra-thin `30px` vertical slider tucked into the right margin (`off` / numeric Y cutoff) to slice roofs and upper floors out of view.
- **Inspecting an Actor:** Click any pin to open its detail card, which shows transform, hash, OOTRR check/logic tree, **Linked actors** (dotted lines drawn in 3D for `Links`, `AiGroups`, `SimultaneousGroups`, and `FarDeleteGroups`), and direct jump buttons to **`Graph`** and **`Data`**.
- **Batch Multi-Select (`Shift+Click`):** `Shift+Click` multiple actors (e.g. a cluster of pots) to highlight them with gold rings. The ribbon reveals **`N selected` → `Batch Name in Logic →`**, which opens the **Logic** tab with those exact actors pre-selected for batch enumeration.
- **Deep Links:** `http://127.0.0.1:47840/#map=<Map>&cam=orbit,<x>,<y>,<z>,<d>,<yaw>,<pitch>`.

## Live Game Tracking, Warp & Teleport

When a game is running (and `--no-live` is not set), `/api/live` polls once per second via `randomizer/mem` to show Link's live position, heading arrow, and collected checks (and auto-cuts height at Link's floor when *Follow Link* is enabled).

With `--playtest <dir>` (or `OOTRR_PLAYTEST_DIR`) pointing to playtest bridge scripts:
- **Warp here** (on a clicked Ground card): validates walkable ground via `spot` rules and sends `POST /api/warp` (origin-checked, user-owned game only).
- **Teleport to map** (top viewport bar): sends `POST /api/teleport` to jump to the open map's default entrance.

## Headless CLI

Run `ootrr-devtools help` (or `ootrr-map help`) for full options. Pass `--game <romfs>` or set `OOTRR_ROMFS`, and pass `--text` for human-readable output (default is single-line JSON).

| Command | Purpose |
|---|---|
| `maps [text]` | List maps matching name or area |
| `find <text>` | Search checks and actors across all maps by name, kind, or hash |
| `actors <map> [target]` | List placed actors (hash, position, yaw, checks) |
| `near <target> [--map <m>]` | Find valid standing positions to interact with an actor/check |
| `spot <map> <x> <y> <z> [--drop <n>]` | Test whether Link or `--for <enemy>` fits at a point (supports `--file points.json`) |
| `place <map>` / `wall <map>` | Sample valid floor or wall (Skulltula) placements |
| `tour <map> <target>` | Compute a short visit order across matching actors |
| `floor <map> <x> <y> <z>` | List floors/ceilings within `--reach` |
| `ray <map> <x> <y> <z> --to\|--dir` | Cast a collision ray and report the first blocking triangle |
| `judge <map> [target]` | Validate placement fit rules on existing actors |
| `audit <map>\|--all` / `show <check>` | Audit check placements, version flags, and optional SVG collision cross-sections (`--cut`) |
| `count <map>` / `datacount` | Actor and filter counts per map |

**Exit codes:** `0` answered, `1` nothing found / doesn't fit, `2` invalid input or unreadable file, `3` `audit`/`show` completed with unread maps or facts.
