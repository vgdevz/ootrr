# Graph Tab (Logic Graphs, EventFlows & Actor Pack Viewer)

Blueprint-style viewer for the game's AINB logic graphs (`v0x408`) and EventFlows (`.bfevfl.zs`), parsed directly on demand from `romfs` and any loaded `--mod` folders (`map/src/graph.rs`, `map/src/eventflow.rs`). No pre-built derived JSON files are required.

## What You Can Inspect

1. **Map `AiGroup` Logic Graphs & Sub-Modules**
   - Browse by map and `AiGroup` (`Banc/<Map>_{Static,Dynamic}.bcett.byml.zs`), with `DungeonRoomID` room numbers.
   - Recursively expands nested `.module.ainb` calls into foldable dashed **frames** with cross-border pin wiring and nested `Path`-bound actor metadata.
2. **All Actor Packs & AI Brains (`Pack/Actor/*.pack.zs`)**
   - Indexes every actor pack in the game (`Enemy`, `Npc`, `Obj`, `DgnObj`, `FldObj`, `Item`, `Player`, `Logic`, `Other`), not just enemies.
   - Loads each actor's pack inventory on demand via `/api/graph/pack?kind=<actor>` and opens any embedded `.ainb` graph (`AI/`, `AS/`, `Logic/`).
3. **Standalone `Sequence/` & `AI/` Graphs**
   - Lists and parses standalone `.ainb` state machines from `Sequence/` and `AI/`.
4. **EventFlows (`Event/EventFlow/*.bfevfl.zs`)**
   - Renders entry points, actions, switch queries with case branches, forks/joins, sub-flow calls, and timelines.
   - Resolves `RSDB/EventSetting` row IDs automatically so `RequestEventName` values jump straight into the target flow.
5. **Trace Forward & Trace Backward**
   - Select any node and click **Trace Forward** (downstream) or **Trace Backward** (upstream) to dim unrelated paths and list every connected actor, trigger, or event.
6. **Live Mod Diff Overlay**
   - When launched with `--mod <dir>`, click **diff vs vanilla** on any Map `AiGroup`, `EventFlow`, `Sequence`/`AI`, or Actor `AI` graph to highlight changed, added, and removed nodes and inspect exact old-to-new parameter diffs.

## Cross-Linking & Deep Links

- The browser URL hash updates live as you browse (`#tab=graph&g=...&n=...`), and legacy bare links (`#g=...`, `#gate=...`, `#gm=...`) route straight to the Graph tab.
- **From `Map`:** Click any actor to open its `AiGroup` or **Actor Pack**.
- **From `Graph`:** Jump directly from a node to its **Actor Pack**, its **EventFlow** (via `RequestEventName` or `SubFlow`), its **GameData flag** in the **Flags** tab, or its **3D Map** position.

## Backend Endpoints

| Endpoint | Description |
|---|---|
| `GET /api/graph/index` | Lists all maps, `AiGroups`, actor packs, `Sequence`/`AI` graphs, and `EventFlows` |
| `GET /api/graph/map?name=<map>[&mod=none]` | Parses and returns all `AiGroup` graphs for one map (with sub-module frames) |
| `GET /api/graph/pack?kind=<actor>` | Returns one actor pack's members and vanilla-vs-mod member diffs |
| `GET /api/graph/check-actor?kind=<actor>[&mod=none]` | Validates an actor pack's components, BFRES skeleton/materials/shapes, anims, bone refs, and RSDB rows |
| `GET /api/graph/ai?kind=<actor>[&mod=none]` | Parses all `.ainb` graphs inside an actor pack |
| `GET /api/graph/ainb?path=<rel>[&mod=none]` | Parses a standalone `Sequence/*.ainb` or `AI/*.ainb` graph |
| `GET /api/graph/eventflow?name=<name>[&mod=none]` | Parses an `EventFlow` (resolving `EventSetting` IDs automatically) |
