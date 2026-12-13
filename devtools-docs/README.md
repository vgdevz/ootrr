# OOTRR DevTools (`ootrr-devtools`)

Unified browser-based developer studio for Ocarina of Time Remake Randomizer, built directly into the `map/` workspace crate (`ootrr-devtools` and `ootrr-map` binaries). Zero external crates beyond the workspace, no frontend build step, and no derived data committed to the repository.

## Quick Start

```powershell
# Build
cargo build --release -p ootrr-map --bin ootrr-devtools

# Run against an extracted romfs (standalone)
target/release/ootrr-devtools <romfs_dir>

# Run with a mod overlay, optional modkit metadata, and an explicit Logic Editor data folder
target/release/ootrr-devtools <romfs_dir> --mod <mod_dir> --modkit <modkit_dir> --data <ootrr_data_dir> --port 47840 --no-browser
```

- Set `OOTRR_ROMFS` to omit `<romfs_dir>` from the command line.
- Set `--data <dir>` (or `OOTRR_DATA_DIR`) to point the Logic Editor at any worktree's `data/` folder without rebuilding `ootrr-devtools`.
- Runs locally on `127.0.0.1` (default port `47822`, configurable with `--port`).
- Passing `--no-live` disables polling for a running game process.
- All game files and `--mod` folders are **read-only**. The only write endpoint is the Logic Editor (`POST /api/editor/apply`), which is origin-checked and allow-listed to the five catalog JSONs under `data/`.

## Tabs & Guides

| Tab | Guide | What it does |
|---|---|---|
| **Map** | [devtools-map.md](devtools-map.md) | 3D collision & actor viewer, mod diff overlay, linked actors, live game tracking / warp, Shift+Click multi-select, and CLI geometry tools |
| **Graph** | [devtools-graph.md](devtools-graph.md) | Blueprint-style viewer for Map `AiGroups` (with foldable sub-modules), all Actor Packs, `Sequence/` & `AI/` graphs, `EventFlow` graphs, Trace Forward/Backward, and live vanilla vs `--mod` diffing |
| **Data** | [devtools-data.md](devtools-data.md) | Live searchable tables for Enemy Kinds, Kill Tracker, Placements, Gates & AiGroups, and Checks |
| **Flags** | [devtools-flags.md](devtools-flags.md) | Global `GameData` flag explorer (`Bool`, `BoolExp`, `Int`, Murmur3 hashes) showing every writer and reader across Banc, Logic, EventFlows, and Challenges |
| **Logic** | [devtools-logic.md](devtools-logic.md) | Repo `data/*.json` catalog editor (verification search, batch pot/actor naming, single-row editing) + Check Dependency Tree |
| **Settings** | [devtools-settings.md](devtools-settings.md) | Game/mod source switcher, running-game bridge status, seed/settings reachability tester |

All six tabs share a stationary top navigation bar, keep the browser address-bar hash synchronized for bookmarking and deep links, and inter-link directly (`Map` ↔ `Graph` ↔ `EventFlow` ↔ `Actor Pack` ↔ `Flags` ↔ `Data` ↔ `Logic`).

## Architecture

- **Backend (`map/src/`):** Pure Rust HTTP server (`serve.rs`, `api.rs`) serving embedded frontend assets (`page.rs`) plus JSON APIs for collision/actors (`maps.rs`, `actors.rs`, `links.rs`), on-demand AINB & sub-module parsing (`graph.rs`), EventFlow graphs (`eventflow.rs`), global GameData flag cross-references (`flags.rs`), live enemy tables (`tables.rs`), repo catalog editing (`editor.rs`), check logic/dependencies (`deps.rs`, `seeds.rs`), and live game memory/warp (`live.rs`, `warp.rs`).
- **Frontend (`map/page/`):** Vanilla ES modules/IIFEs with zero `innerHTML` or `eval`, verified by `page::tests` (`cargo test -p ootrr-map --bin ootrr-devtools`).

## Backlog

- **Live Flags & Live EventFlows (Longshot HTTP Server):** Once the Longshot HTTP server is available, plug real-time flag polling into the **Flags** tab (`Live` column and detail card) and highlight currently active `EventFlow` / `AiGroup` nodes in real time inside the **Graph** tab.
