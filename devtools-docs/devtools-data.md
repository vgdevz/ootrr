# Data Tab (Enemy Tables, Kill Tracker & Checks)

Fast, filterable, sortable tables computed live from `romfs` + `--mod` (`map/src/tables.rs`, `GET /api/tables/summary`), optionally enriched with Enemy Rando tracking metadata when `--modkit <dir>` is passed.

## Sub-Tabs

- **Enemy Kinds:** Every vanilla and custom `Enemy_*` kind, with `Name`, `Actor Kind`, `Goal`, `Status` (`placed`, `needs fixing`, `in scope, not yet`, `out of scope`), `Source` (`vanilla` / `custom`), `Family`, `Rank`, `Count`, `Note`, and one-click links to **Pack / AI** (`Graph`) and **Placements**.
- **Kill Tracker** *(filter view inside `Enemy Kinds`)*: Click the **`Kill Tracker`** chip in the filter bar to focus exclusively on `in_goal` enemy kinds and swap the columns to the 10 sortable weapon columns (`Sword`, `Bomb`, `Boomerang`, `Stick`, `Slingshot`, `Hammer`, `Din's Fire`, `Hookshot`, `Shield`, `Bow` rendered as `yes`, `no`, or blank dash), `Pairs` (`dies_by_combo`), and `can_kill` (flagged red if missing).
- **Placements:** Every placed enemy across all maps with `Map`, `Kind`, `Goal`, `Status` (`swapped`, `needs fixing`, `in scope, not yet`, `out of scope`), `Scope`, `Hash`, `Note`, and direct jumps to **`Map`** and **`Graph`**.
- **Gates & AiGroups:** Enemy-linked logic groups and gates with gate goal/swap status, enemy counts, and links to **`Graph`** and **`Map`**.
- **Checks:** All randomizer checks from `/api/search` (name, area, maps) with direct links to **`Map`** and **`Logic`** (Dependency Tree).

## Standalone vs `--modkit` Mode

The source pills on the right of the toolbar show which data layers are active:
- **Standalone (no `--modkit`):** Works out of the box from `romfs` + `ootrr` repo data alone, computing counts, placements, packs, and `AiGroups` live.
- **With `--modkit <dir>`:** Automatically reads `modkit/data/{enemy_kinds,enemy_placements,gates,goal-rules}.json` to apply the exact Enemy Rando goal rules, `needs fixing:` statuses, difficulty ranks, `dies_by_*` kill matrix, and placement exceptions.
