# OOTRR DevTools (`ootrr-devtools`)

Unified browser-based developer studio for Ocarina of Time Remake Randomizer, built directly into the `devtools/` workspace crate (`ootrr-devtools` binary). Zero external crates beyond the workspace, no frontend build step, and no derived data committed to the repository.

## Quick Start

```powershell
# Build
cargo build --release -p ootrr-devtools

# Run against an extracted romfs (standalone)
target/release/ootrr-devtools <romfs_dir>

# Run with a mod overlay and an explicit Logic Editor data folder
target/release/ootrr-devtools <romfs_dir> --mod <mod_dir> --data <ootrr_data_dir> --port 47840 --no-browser

# Also enable WIP Longshot / modkit tools (Enemies, Skulltulas, Silver, Recolor, Warp/Teleport/Spawn)
target/release/ootrr-devtools <romfs_dir> --longshot-mod <longshot_mod_dir> --port 47840 --no-browser
```

- Set `OOTRR_ROMFS` to omit `<romfs_dir>` from the command line.
- Set `--data <dir>` (or `OOTRR_DATA_DIR`) to point the Logic Editor at any worktree's `data/` folder without rebuilding `ootrr-devtools`.
- Runs locally on `127.0.0.1` (default port `47822`, configurable with `--port`).
- Passing `--no-live` disables polling for a running game process.
- All game files and `--mod` folders are **read-only**. Core Logic writes go through `POST /api/editor/apply` and `POST /api/logic-win/save` (origin-checked, targeting `--data`). When `--longshot-mod <dir>` is passed, additional modkit editors (`POST /api/placements/edit`, `POST /api/gates/edit`, `POST /api/silver-rooms`, `POST /api/gs/save`) become active against `<dir>/data/`.

## Tabs & Guides

| Tab | Guide | What it does |
|---|---|---|
| **Map** | [docs/map.md](docs/map.md) | 3D collision & actor viewer, mod diff overlay, linked actors, live game tracking / warp, Shift+Click multi-select, and CLI geometry tools |
| **Graph** | [docs/graph.md](docs/graph.md) | Blueprint-style viewer for Map `AiGroups` (with foldable sub-modules), all Actor Packs, `Sequence/` & `AI/` graphs, `EventFlow` graphs, Trace Forward/Backward, and live vanilla vs `--mod` diffing |
| **Data** | [docs/data.md](docs/data.md) | Live searchable tables for Enemy Kinds, Kill Tracker, Placements, Gates & AiGroups, and Checks |
| **Flags** | [docs/flags.md](docs/flags.md) | Global `GameData` flag explorer (`Bool`, `BoolExp`, `Int`, Murmur3 hashes) showing every writer and reader across Banc, Logic, EventFlows, and Challenges |
| **Logic** | [docs/logic.md](docs/logic.md) | Repo `data/*.json` catalog editor (verification search, batch pot/actor naming, single-row editing) + Check Dependency Tree |
| **Actor Modifier** | [docs/actor-modifier.md](docs/actor-modifier.md) | **Color** recolors a live actor and copies a recipe. **Scale** edits the Random Enemy Sizes tiers in `enemy_sizes.json` (`GET`/`POST /api/enemies/sizes`), with a Visual preview and a Playtest hitbox spawn |
| **Settings** | [docs/settings.md](docs/settings.md) | Game/mod source switcher, running-game bridge status, seed/settings reachability tester |
| **Actor Validator** | [docs/check-actor.md](docs/check-actor.md) | Offline actor pack validator (`check-actor` CLI & `/api/graph/check-actor` API) checking components, BFRES skeletons/materials/shapes, anim clips, bone refs, and RSDB rows |

All seven tabs share a stationary top navigation bar, keep the browser address-bar hash synchronized for bookmarking and deep links, and inter-link directly (`Map` ↔ `Graph` ↔ `EventFlow` ↔ `Actor Pack` ↔ `Flags` ↔ `Data` ↔ `Logic`).

## Live JSON Endpoints (`http://127.0.0.1:47840`, `ootrr-devtools`)

(Parsed live on demand from `romfs`, active `--mod`, and optional `--longshot-mod`, with no stale derived files.)

- `GET /api/graph/ai?kind=<ActorKind>[&mod=none]`: Full parsed `.ainb` node/wire/param graphs for every AI brain, action, and module inside an actor's `.pack.zs`. Use it to inspect or diff an enemy's behavior tree when fixing broken AI, attacks, aggro, or death triggers.
- `GET /api/graph/pack?kind=<ActorKind>`: Complete inventory of `Pack/Actor/<Kind>.pack.zs` for any of the 8,373 actors (not just enemies), with file types, sizes, flattened `.bgyml` fields on modded packs, and changed/added/removed diff vs vanilla. Use it to see what files an actor depends on or verify what a mod actually changed inside a pack.
- `GET /api/graph/check-actor?kind=<ActorKind>[&mod=none]`: Offline structural validator for any actor pack (also available via CLI as `ootrr-devtools check-actor <ActorKind> [--mod <dir>]`). Walks the `ActorParam`/`ModelInfo`/`AnimationParam` `$parent` chains, extracts BFRES `FMDL`/`FSKL` bones/materials/shapes and `.anim.bfres.zs` clips, flags missing skeleton bone refs and `ControllerSetParam` LookIK mismatches, and verifies `ActorInfo`/`GameActorInfo`/`Tag` RSDB rows.
- `GET /api/graph/map?name=<MapName>[&mod=none]`: Every `AiGroup` logic graph in a map, including expanded nested `.module.ainb` sub-module frames, cross-border wires, room IDs, and bound actor metadata. Use it to trace how switches, enemies, counters, doors, and chests are wired in a room (and diff vanilla vs `--mod`).
- `GET /api/graph/eventflow?name=<FlowOrEventSettingId>[&mod=none]`: Parsed EventFlow graph (entry points, actions, switch queries/cases, sub-flows, timelines), automatically resolving `RSDB/EventSetting` IDs from `RequestEventName`. Use it to see what flags, items, or actors a cutscene or NPC script touches before editing or skipping it.
- `GET /api/graph/ainb?path=<Sequence/...ainb>[&mod=none]`: Parsed standalone `.ainb` state machine from `Sequence/` or `AI/`. Use it when debugging scene/dungeon flow or top-level game sequences.
- `GET /api/flags/summary` & `GET /api/flags/detail?q=<NameOrHash>`: Whole-game `GameData` flag index (`Bool`, `BoolExp` formulas, `Int`, etc.) listing every static writer and reader across Banc actors, `Logic/*.ainb`, EventFlows, and `RSDB/Challenge`. Use it to answer "what sets this flag?" and "what breaks if I flip this flag?".
- `GET /api/placements[?map=<MapName>]`: The records of `<dir>/data/enemy_placements.json` (`--longshot-mod <dir>`; all, or one map variant's), with the file's `version` and each record's `rev`, which an edit sends back.
- `POST /api/placements/edit`: Adds, changes or deletes one placement record: `{"op":"add","version":V,"record":{...}}` (no `id` and the server picks one), `{"op":"update","id":ID,"version":V,"rev":R,"record":{fields to set},"unset":[fields to drop]}`, `{"op":"delete","id":ID,"version":V,"rev":R}`. Only the touched record's bytes change, and every other record and its `notes` stay byte-identical, written via a temp file rename. When the file changed on disk since `version`, the edit is made again on the new file if the touched record's `rev` still matches, else refused (409). The reply is `{op, id, record (as saved, null after a delete), rev, version, changed, reapplied}`.
- `GET /api/gates[?map=<MapName>]`: The records of `<dir>/data/gates.json` (`--longshot-mod <dir>`; an object keyed by gate id: `{"version","gates":{id:record},"revs":{id:rev}}`, where `?map=` matches the record's `map` exactly).
- `POST /api/gates/edit`: Adds, changes or deletes one custom gate (an id starting `extra/gate_`, with any other id refused as 400). Same body, origin check, changed-on-disk rule, byte-identical untouched records, temp file and reply as the placement edit, with the id kept apart from the record: `{"op":"add","version":V,"id":"extra/gate_NN"(optional: the next free number),"record":{...}}`, `{"op":"update","id":ID,"version":V,"rev":R,"record":{fields to set},"unset":[...]}`, `{"op":"delete","id":ID,"version":V,"rev":R}`. Both file kinds go through `records.rs`.
- `GET /api/gates/zone-check?id=<extra/gate_NN>&center=<x>,<z>&half=<w>,<d>&yaw=<radians>`: Read only. Answers whether a trigger zone (not yet saved, or saved) could fire from the wrong side of its gate's walls, by the randomizer's own rule (`difficulty::gates::zone_room`, the same code `area_box` uses): the guard side is the side of each saved wall where the gate's first guard stands (the placement with `"gate": id` that sorts first by id), and the zone's nearest corner must stay `INSET` (3.5) clear of every wall line. Reply `{id, inset, level: "ok"|"warn", guard: {id, pos}|null, walls: [{wall, room, near, across}], text}`. `room` is the corner's distance from the wall line on the guard side (negative: across it). A gate with no guard answers `warn` with `guard: null`. 404 without `--longshot-mod` or for an unknown gate, 422 for a wall that is not two points.
- `GET /api/gates/zone-new?a=<x>,<y>,<z>&b=<x>,<y>,<z>&spot=<x>,<y>,<z>`: Read only. The trigger zone of a new gate by the randomizer's own rule (`difficulty::gates::area_box`, radius 10, as the 21 built-in gates got theirs): the wall from `a` to `b`, the guard side the side `spot` is on. Reply `{zone: {center: [x, y, z], half: [w, d], height, yaw: 0}, radius, room, level: "ok"|"warn", text}`. The zone's floor y is the spot's y minus 1, as in `area_at`. 400 for two ends under 0.1 apart or a spot on the wall's line. A gate's `barrier.spot` (the clicked guard side) stands in for a guard in `zone-check` while the gate has none.
- `GET /api/enemies/sizes` & `POST /api/enemies/sizes`: The size tiers of `enemy_sizes.json` with names and vanilla body sizes, and a save of one enemy's changed tier scales that recomputes their six stat multipliers and marks them hand-tuned. Works without `--longshot-mod` and never reads or writes `<dir>/data/` of `--longshot-mod`. See [docs/actor-modifier.md](docs/actor-modifier.md) for the bodies and the Data path rule.
- `GET /api/tables/summary`: Combined live view of Enemy Kinds, Kill Tracker, Placements, and Gates/AiGroups merged from `romfs`, `--mod`, and optional `--longshot-mod` `<dir>/data/`. Use it for quick programmatic queries across all enemy-rando state at once.

## Architecture

- **Backend (`devtools/src/`):** Pure Rust HTTP server (`serve.rs`, `api.rs`) serving embedded frontend assets (`page.rs`) plus JSON APIs for collision/actors (`maps.rs`, `actors.rs`, `links.rs`), on-demand AINB & sub-module parsing (`graph.rs`), actor pack validation (`check_actor.rs`), EventFlow graphs (`eventflow.rs`), global GameData flag cross-references (`flags.rs`), live enemy tables (`tables.rs`), repo catalog editing (`editor.rs`), placement and gate editing (`placements.rs`, `gates.rs` over the shared `records.rs`), check logic/dependencies (`deps.rs`, `seeds.rs`), and live game memory/warp (`live.rs`, `warp.rs`).
- **Frontend (`devtools/page/`):** Vanilla ES modules/IIFEs with zero external libraries or build step, verified by `page::tests` (`cargo test -p ootrr-devtools`) and `devtools/page/test/*.mjs` (`node --test`).

## Backlog

- **Live Flags & Live EventFlows (Longshot HTTP Server):** Once the Longshot HTTP server is available, plug real-time flag polling into the **Flags** tab (`Live` column and detail card) and highlight currently active `EventFlow` / `AiGroup` nodes in real time inside the **Graph** tab.
