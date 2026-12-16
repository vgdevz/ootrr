# Actor Modifier Tab

Live look and size tuning for actors in a running game. The tab has two sub-tabs, **Color** and **Scale**, and one shared bar above them with the game connection dot, the Longshot PID selector and the **Control this game** button. Both sub-tabs act on the game picked there.

- Address: `#tab=actor_mod&sub=color` and `#tab=actor_mod&sub=scale&kind=<EnemyKind>`. The old `#tab=recolor` address opens **Color**.
- Everything that touches a running game needs `--longshot-mod <dir>` and a controllable game. Without them the spawn buttons are disabled and say why. Browsing, editing and **Save** on **Scale** still work.

## Color

Recolors one actor in the running game and hands back a recipe for the randomizer.

- **Pick an actor:** **Spawn & Freeze** an enemy from the list (or a typed actor name) at a set distance in front of Link, **Scan Nearby** and pick one, or **Use Z-Target**.
- **Tune it:** the Actor Controls card sets `extra_color` (color, alpha, boost) and model scale live, also while the actor is frozen. **Freeze**, **Refresh**, **Reset to Vanilla** and **Daytime (12:00)** help with a steady look.
- **Take it away:** **Copy JSON Recipe** and **Copy Rust Snippet** copy the current values. Nothing is written to disk.
- **Calls:** every action is one `POST /api/recolor/game` with an `op` (`nearby`, `spawn`, `get`, `set`, `diff`, `freeze`, `reset`, `noon`).

## Scale

Edits the size tiers that Random Enemy Sizes uses, one enemy at a time.

- **Picker (left):** every enemy in `enemy_sizes.json` with its name, vanilla body size and tier summary. Filter by name, kind or sized actor, show hand-tuned enemies only, and sort by vanilla size, name or hand-tuned first.
- **Tiers:** `XS` and `S` take a scale from 0.05 to below 1. `L` and `XL` take a scale above 1 up to 20. `M` is the vanilla enemy at scale 1 and is not stored. A tier the enemy lacks can be ticked on. A saved tier cannot be removed here.
- **Auto S/L from XS/XL:** sets `S` to the square root of `XS` and `L` to the square root of `XL`, rounded to 3 decimals.
- **Readout:** the table shows the body size and the six stat multipliers (`hp_mult`, `damage_mult`, `speed_mult`, `turn_speed_mult`, `attack_interval_mult`, `sight_mult`) each scale gives, exactly as **Save** writes them.
- **Save:** writes only the changed tiers and marks them hand-tuned. **Save** is disabled while a save is running, and a slider moved during that time stays unsaved. **Revert** returns to the saved scales. Picking another enemy drops unsaved edits and the status line names the dropped tiers.

### Visual preview and Playtest hitbox

The two spawn cards answer different questions.

| | Visual preview | Playtest hitbox |
|---|---|---|
| Spawns | the vanilla enemy | the cloned `Enemy_C_<Tier>_<Stem>` actor from the loaded mod |
| Size comes from | the slider, saved or not | the scale the mod was built with |
| Hitbox and stats | vanilla | scaled |
| Needs a mod rebuild | no | yes |
| Calls | `POST /api/game/spawn`, then `POST /api/recolor/game` (`set` `scale`) | `POST /api/game/spawn` |

- **Visual preview:** **Spawn XS** to **Spawn XL** place one enemy, and **Spawn Lineup (XS–XL)** places all five side by side in front of Link. Dragging a slider afterwards resizes that tier's preview live. The resize calls go through one queue, so only the latest value per actor is sent. Picking another enemy during a spawn stops the run, and the actors already spawned are no longer resized.
- **Playtest hitbox:** use it to judge how the size plays. Save, build a mod with `feature-random-enemy-sizes` from the saved file, load it in the game, then spawn the clone. When the loaded mod lacks the clone, or the slider differs from the saved scale, the card says so.

## `GET /api/enemies/sizes`

Read only. Works without `--longshot-mod`.

```
{"found": true, "path": "<shown path>/enemy_sizes.json", "weights": {...}, "kinds": [
  {"kind": "Enemy_Amos", "name": "Armos", "body_size": 1.925, "hand_tuned": false, "tiers": {
    "XS": {"actor": "Enemy_C_XS_Amos", "scale": 0.4, "hp_mult": 0.4, "damage_mult": 0.577, "speed_mult": 1.51,
           "turn_speed_mult": 1.51, "attack_interval_mult": 0.662, "sight_mult": 0.76, "overrides": {...}, "hand_tuned": false}
  }}
]}
```

- `name` and `body_size` come from `enemy_kinds.json` beside the file (`body_size` is the larger of twice `body.radius` and `body.height`). Both are `null` when the kind or its body is missing.
- A missing file answers 200 with `"found": false`, the path that was tried and an empty `kinds`. With no data folder at all `path` is `null`. A file that is not JSON or has no `kinds` object answers 422.

## `POST /api/enemies/sizes`

Body: `{"kind": "Enemy_Amos", "tiers": {"XS": {"scale": 0.35}, "XL": {"scale": 3.333}}}`. Reply: `{"ok": true, "path": ..., "kind": {the row as GET shows it}}`.

- Each given tier gets the scale rounded to 3 decimals, the six multipliers recomputed from it (exponents 1.0, 0.60, -0.45, -0.45, 0.45, 0.30, as in `gen_enemy_sizes.py`) and `"hand_tuned": true`. Its `actor` and `overrides` are kept. A new tier gets the actor name `Enemy_C_<Tier>_<Stem>` and empty overrides.
- `version`, `weights`, `kinds_from`, every other kind and every tier not named stay as they were. The file is written to `enemy_sizes.json.tmp`, flushed to disk and renamed over the old file.
- Origin-checked like the other save routes (403), JSON only (415). 400 for a bad body: no kind, no tiers, an unknown tier, a scale that is not a number, outside 0.05 to 20, or on the wrong side of 1 after rounding. 404 when no data folder is set, the file is missing or the kind has no entry.

## Data path rule

Both routes use the first folder in this list that fits:

1. The **Data path** from Settings (`--data`), when it holds `enemy_sizes.json`, `enemy_kinds.json`, `enemy_placements.json` or `gates.json`.
2. With `--longshot-mod <dir>`: the `data/` folder of the ootrr worktree named in `<dir>/data/enemy-tables-source.json`, when it holds one of those files.
3. The Logic Editor data folder: the Data path, else `OOTRR_DATA_DIR`, else `data/` beside the working folder or the program.

`<dir>/data/` of `--longshot-mod` is never used, at any step, even when it is set as the Data path or holds its own `enemy_sizes.json`. That copy is not what the randomizer builds from. When nothing else fits, GET answers `"found": false` and POST answers 404.
