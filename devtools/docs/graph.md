# Graph Tab (Logic Graphs, EventFlows & Actor Pack Viewer)

Blueprint-style viewer for the game's AINB logic graphs (`v0x408`) and EventFlows (`.bfevfl.zs`), parsed directly on demand from `romfs` and any loaded `--mod` folders (`devtools/src/graph.rs`, `devtools/src/eventflow.rs`). No pre-built derived JSON files are required.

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

- The browser URL hash updates live as you browse (`#tab=romfs&sub=graph&g=...&n=...`), and legacy links (`#tab=graph&...`, bare `#g=...`, `#gate=...`, `#gm=...`) route straight to **`RomFS` -> `Graph`**.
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

## Frontend Architecture & Protocol (`devtools/page/graph/`)

- **Zero HTML/eval:** `logic-graphs.js`, `node-graph.js`, `packview.js`, and `palette.js` build all DOM and SVG via `createElement` / `createElementNS` and `textContent` only.
- **URL Hash State Keys:** `m` (map), `g` (group/pack key, e.g. `kind:<kind>` or map group key), `n` (selected node id or pack file path), `f` (comma-separated folded frame ids), filter keys `fm`/`fg`/`fe`/`ff`/`fk`/`fs`/`fd`/`fv`, gate keys (`gate=<id>`, `gv=1` for single-gate role graph, `gm=<map>` for whole-map gate graph), `q` (palette search query), neighbourhood keys (`nb`, `no`, `c`), `gd` (`0` hides GameData star hubs), `h` (hidden file types in pack view, or comma-separated hidden roles in gate drawings where `'none'` means none hidden), and `d` (`1` for "only what differs" in pack view).
- **Iframe `postMessage` Contract (`t: 'ootrr-table', v: 1`):**
  - Child -> Parent: `{ t: 'ootrr-table', v: 1, op: 'ready' }`, `{ op: 'state', s: <queryString>, push: <bool> }`, and `{ op: 'tab', tab: 'enemy-kinds', s: <tableState> }`.
  - Parent -> Child: `{ t: 'ootrr-table', v: 1, op: 'init' | 'link', s: <queryString> }`.
  - Parent calls into child via `window.GraphBridge` (`openGroup`, `openKind`, `openEventFlow`).
- **`localStorage` Keys:** `logic-graphs.card` (`{ pinned, open }`), `logic-graphs.recent` (last 15 opened kinds/groups), `logic-graphs.drawer-tab` (`kinds`/`maps`/`gates`/`recent`), and `logic-graphs.spec` (per-node design annotations).
- **NodeGraph Layout (`node-graph.js`):** Recursive per-level layout (`null` top level, then each unfolded sub-module frame); longest-path column assignment for signal/effect wires (cycles capped at `nodeCount`), then `link`-wire fallback placement for nodes without flow wires, then 4 alternating barycentre sweeps (`pred`/`succ`), column-skipping Bezier clearance routing around intermediate boxes (`CLEAR = 12`), and GameData dashed star hubs above participating getters/setters (`isOurs` marks `EventFlow`, `isOurPin` marks `Links`).
- **PackView (`packview.js`):** Converts `GET /api/graph/pack?kind=<actor>` into a synthetic graph (`kind` -> `pack` -> file-type group boxes -> file boxes + external reference boxes). Default-hidden types (`physics`, `model`, `other`, `extfile`) start toggled off (`h` hash omitted when at defaults, `'none'` when all shown).
- **Command Palette Search (`palette.js`):** Supports space-separated words, `"quoted phrases"`, and `-exclusions`; ranks whole-word/phrase title matches (`100`) above prefix (`60`), substring (`40`), and haystack matches (`10`), with a `+5` boost for custom actor copies and incremental deep-search indexing across loaded map graphs.
