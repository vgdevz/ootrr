# Actor Pack Validator (`check-actor`)

Offline structural validator for any actor pack (`Pack/Actor/<ActorKind>.pack.zs`) in `romfs` or a `--mod` overlay (`devtools/src/check_actor.rs`). Designed to catch actor spawn failures, model/skeleton mismatches, and RSDB registration bugs before launching the game.

## Usage

### CLI

```powershell
# Validate a vanilla actor in romfs (uses OOTRR_ROMFS if <romfs_dir> is omitted)
ootrr-devtools check-actor Enemy_Tektite_Red

# Validate a custom or modified actor in a built mod
ootrr-devtools check-actor Enemy_Tektite_Red_Indoor --mod <mod_dir>
```

Exits with status code `0` when `"ok": true` (zero errors) and `1` otherwise.

### HTTP Endpoint

```
GET /api/graph/check-actor?kind=<ActorKind>[&mod=none|<index>]
```

- By default, selects the highest-priority `--mod` layer that contains `Pack/Actor/<ActorKind>.pack.zs`, falling back to vanilla `romfs`.
- Pass `&mod=none` to validate the vanilla actor even when `--mod` is loaded.

## What It Checks

1. **`ActorParam` `$parent` chain & components:** Walks `Actor/<Kind>.engine__actor__ActorParam.bgyml` through all `$parent` links, detecting missing `ActorParam` files, invalid BYML, or `$parent` cycles, and resolves the effective `Components` map.
2. **BFRES model & skeleton (`FMDL` / `FSKL`):** Resolves `ModelInfoRef` (following `$parent` inheritance), loads `Model/<ModelProjectName>.<FmdbName>.bfres.zs`, and extracts every bone, material, and shape name.
3. **Animation resources (`*.anim.bfres.zs`):** Resolves `AnimationRef` (following `$parent` inheritance), verifies every referenced `Model/<Proj>.anim.bfres.zs` exists, and lists its animation clip names.
4. **Component bone references & `ControllerSetParam` integrity:**
   - Checks every active `.bgyml` inside the pack for bone references (`*BoneName`, `*Bone`, `BindBone`, `BaseBone`, `TrackBoneName`) missing from the model's `FSKL` skeleton (reported in `warnings` and `missing_bones`).
   - Checks `ControllerSetParam/` files for `LookingControllerNamePathAry` entries that are missing from `LookIKControllerNamePathAry` (reported in `warnings`).
5. **RSDB table consistency:** Verifies `ActorInfo`, `GameActorInfo`, and `Tag` all have rows for `<Kind>`, and checks that `ActorInfo`'s `ModelProjectName`, `FmdbName`, and `AnimationResources` match the pack's `ModelInfo` and `AnimationParam`.

## Output Shape

```json
{
  "ok": true,
  "kind": "Enemy_Tektite_Red",
  "errors": [],
  "warnings": [],
  "model": {
    "file": "Model/Enemy_Tektite_Red.Enemy_Tektite_Red.bfres.zs",
    "project": "Enemy_Tektite_Red",
    "fmdb": "Enemy_Tektite_Red",
    "bones": ["Root", "..."],
    "materials": ["Mt_Body_Enemy_Tektite_Red", "..."],
    "shapes": ["..."]
  },
  "as_ref": "?AS/Enemy_Tektite_Red.root.asb",
  "anims": {
    "Enemy_Tektite_Red_Animation": ["Wait", "..."]
  },
  "missing_bones": [],
  "active_files": 147,
  "components": {
    "ModelInfoRef": "?Component/ModelInfo/Enemy_Tektite_Red.engine__component__ModelInfo.bgyml",
    "AnimationRef": "?Component/AnimationParam/Enemy_Tektite_Red.engine__component__AnimationParam.bgyml"
  }
}
```
