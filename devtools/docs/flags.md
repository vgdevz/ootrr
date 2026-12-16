# Flags Tab (Global GameData Flag Explorer)

Searchable whole-game index of `GameData` flags built lazily on first open from `GameData/GameDataList.Product.*.byml.zs`, `RSDB/Challenge.Product.*.rstbl.byml.zs`, `Logic/*.ainb`, `Banc/*/*.bcett.byml.zs`, `Event/EventFlow/*.bfevfl.zs`, and recovered Murmur3 names (`data/flag_names.tsv`).

## What You Can Inspect

- **Search & Filter:** Filter by flag name, hex hash, decimal hash, type (`Bool`, `BoolExp`, `Int`, `Float`, `Enum`, `String`), or cross-reference source (`Has Writers`, `Has Readers`, `EventFlow`, `Banc Actors`).
- **Flag Detail Inspector:** Click any flag to see its Murmur3 hash, type, default value, save-file status, `BoolExp` formula operands (clickable), and every static **Writer** and **Reader** across the entire game.
- **Cross-Jumping:** Jump directly from any writer or reader row to the exact actor on the **3D Map**, the **Logic Graph** group, or the **EventFlow** graph.
- **Deep Links:** Supports `#tab=romfs&sub=flags&q=...&filter=...&flag=<name_or_hash>` (the Flags table lives under **`RomFS` -> `Flags`**; legacy `#tab=flags&...` links redirect). Clicking any GameData flag inside a Graph node's details card opens that flag directly here.

## Backend Endpoints

| Endpoint | Description |
|---|---|
| `GET /api/flags/summary` | Returns counts, type breakdown, and the summary table for all indexed flags |
| `GET /api/flags/detail?q=<name_or_hash>` | Returns metadata, `BoolExp` operands, and full writer/reader cross-references for one flag |

## Backlog (Longshot HTTP Server Integration)

The **Flags** tab table and detail inspector already include a `Live` value column and status indicator (`longshot-pending`). Once the Longshot HTTP server is ready:

1. Poll live `GameData` flag values from the running game and populate the `Live` column with real-time change highlights (recently flipped flags).
2. Add a live filter chip ("Changed recently" / "Currently true") to discover undocumented flags by playing the game and watching them flip.
3. Highlight currently executing `EventFlow` and `AiGroup` nodes in real time in the **Graph** tab.
