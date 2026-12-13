# Logic Tab (Logic Editor & Dependency Tree)

Combines a repo-backed **Logic Editor** for maintaining `ootrr/data/*.json` catalogs with the interactive **Dependency Tree** for inspecting check requirements.

## Logic Editor

Reads and edits the five location catalog files in `data/` directly (`map/src/editor.rs`). Pass `--data <dir>` (or set `OOTRR_DATA_DIR`) to target a specific worktree's `data/` folder when running a shared pre-built binary:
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
- Saves go through `POST /api/editor/apply`, which enforces same-origin checks, allow-lists only the 5 catalog files, and writes atomically via `.tmp` + rename.

## Dependency Tree

Switch to the **Dependency Tree** sub-tab (or click **Deps** on any row / **What it depends on** on a Map card) to expand the full recursive requirement tree for any check or item:
- **Blue left border:** all child requirements are needed (`AND`).
- **Green left border:** any one child requirement is enough (`OR`).
- Rebuilds automatically when settings or seed change in the **Settings** tab.
