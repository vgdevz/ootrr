# Logic Tab (Logic Editor & Dependency Tree)

Combines a repo-backed **Logic Editor** for maintaining `ootrr/data/*.json` catalogs with the interactive **Dependency Tree** for inspecting check requirements.

## Logic Editor

Reads and edits the five location catalog files in `data/` directly (`devtools/src/editor.rs`). Pass `--data <dir>` (or set `OOTRR_DATA_DIR`) to target a specific worktree's `data/` folder when running a shared pre-built binary:
- `locations.json`
- `pots_catalog.json`
- `pots_remake.json`
- `free_remake.json`
- `rocks_catalog.json`

### Searching & Verification Filtering

Filter rows by free-text search (name, area, hash, region, rule), **Kind** (`gs`, `pot`, `crate`, `chest`, `freestanding`, etc.), **Area**, **File**, and **Verification status**:
- `Not Verified` / `Verified`
- `Pooled` (`conf == "pool"`)
- `Likely / Guess` (`grade` is `likely` or `guess`)
- `Item / Forced` (`conf` is `item` or `forced`)
- **`Unverified GSs`:** One-click preset (`Kind = gs`, `Verification = Not Verified`), which you can pair with `Area` (e.g. `Kakariko Village`) to audit unverified Skulltulas immediately.

### Batch Naming & Verification

1. Select rows via checkboxes in the table, or `Shift+Click` a cluster of actors directly on the 3D **Map** and click **`Batch Name in Logic →`**.
2. In the batch bar, enter a base name (e.g. `Market Pot House Pot`) and starting index (default `1`).
3. Verify the live preview (`Market Pot House Pot 1, Market Pot House Pot 2, Market Pot House Pot 3...`) and click **`Batch Rename & Save`**, **`Mark Verified`**, or **`Mark Unverified`**.

### Single-Row Editing & Safety

- Click **Edit** on any row to open the right-hand drawer and edit `name`, `area`, `kind`, `verified`, `conf`, `grade`, `region`, and `rule`, with read-only hash/evidence references and a **Show on Map** button.
- Saves go through `POST /api/editor/apply`, which enforces same-origin checks, allow-lists only the 5 catalog files, and writes atomically via `.tmp` + rename. A save keeps the text of every row it does not change (`devtools/src/patch.rs`), so the diff holds only the edit.
- Every edit that names a row by `idx` (`/api/editor/apply`, `/associate`, `/vanilla`, `/retire` by index, and each `remove_from` entry of `/associate` and `/create`) also sends `was`, the row's name as the page loaded it. If the file changed on disk and that row now holds another name, nothing is saved and the answer is `409`: reload the page and make the edit again. An `idx` without `was` is refused with `400`.

## Cross-Map Hashes

Switch to the **Cross-Map Hashes** sub-tab (or open it from the **Map** tab's **Audit ▾** popover or any selected actor's card) to find actors that share the same `Gyaml` name and position (within tolerance, default `0.5`) across sibling maps in the same area (e.g. `KokiriForest_Child` vs `KokiriForest_Adult`) with different hash IDs:
- **Map card inspection:** Selecting an actor on the 3D **Map** automatically lists matching sibling-map actors with their hashes, Banc files, drop items, catalog associations, a one-click jump to the sibling map, and an inline **Associate in catalog…** panel.
- **List view & filtering:** Scan all multi-map areas (or filter to one area), toggle between **Locations & check actors** and **All actors**, view associated **OOTRR Location(s)** alongside catalog rows, and filter by association status (`partial`, `split`, `unmapped`, `linked`).
- **Associating hashes (`POST /api/editor/associate`):** Merges selected actor hashes and Banc file paths into a target row in `locations.json` or `pots_catalog.json`, optionally removes a misplaced hash from another row in the same file, optionally updates `age`, writes atomically, and reloads in-memory catalog names live. (Single-hash catalogs such as `pots_remake.json`, `free_remake.json`, and `rocks_catalog.json` remain guarded at 1 hash per row.)
- **Creating & retiring entries (`POST /api/editor/create`, `POST /api/editor/retire`):** Create a new location entry pre-filled from matched actors (from the Cross-Map drawer or Map actor card), or toggle a row's `"retire"` status in `rocks_catalog.json` and pot/crate/beehive/flying-pot/rock/grass rows in `locations.json` from the Logic Editor or Cross-Map drawer.

## Vanilla Drops

Switch to the **Vanilla Drops** sub-tab to audit base-game actor drops against `data/logic/vanilla.json` and the 5 location catalogs (`GET /api/drops/audit`, `GET /api/drops/actor`):
- **Map card inspection:** Selecting any actor on the 3D **Map** displays its base-game vanilla drop (`Drop__DropActor`, actor identity, or resolved `Drop__DropTable` subtable) and flags mismatches against `data/logic/vanilla.json` with a direct jump to **Vanilla Drops**.
- **Drop Mismatches:** Lists catalog locations whose `data/logic/vanilla.json` drop disagrees with a linked actor's base-game drop **only when the actor has a single deterministic drop under normal conditions** (direct `Drop__DropActor`, actor-identity checks like Gold Skulltulas/Cows/Scrubs, or single-entry `Drop__DropTable` subtables). Click **Edit / Match** to open a searchable combobox over `data/items.json` (filter by item name or actor Gyaml) and save updates to the catalog row and/or `data/logic/vanilla.json` via `POST /api/editor/vanilla`.
- **Unmatched Vanilla Drops:** Lists entries in `data/logic/vanilla.json` that do not match any active catalog location name (or have no actor refs on any map). Click **Rename Location…** to search catalog locations (ranked by area, vanilla drop, and expected actor) and rename a catalog row to match that `vanilla.json` location name.

## Dependency Tree

Switch to the **Dependency Tree** sub-tab (or click **Deps** on any row / **What it depends on** on a Map card) to expand the full recursive requirement tree for any check or item:
- **Blue left border:** all child requirements are needed (`AND`).
- **Green left border:** any one child requirement is enough (`OR`).
- Rebuilds automatically when settings or seed change in the **Settings** tab.
