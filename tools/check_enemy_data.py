"""Checks the enemy data files against their JSON Schemas and against each other.

    python tools/check_enemy_data.py [--data DIR] [--insanity]

Checks data/enemy_kinds.json, data/enemy_placements.json and data/gates.json (each only if it
exists) against data/schemas/<name>.schema.json, then the cross references: a placement's kind is
a kind, a custom kind's base is a kind, placement ids are unique, a gate attachment names a gate,
a gate watches placements that exist, a kind that can be placed (may be drawn by the randomizer) has the
anchors and needs the fit rule reads, no kind needs less room than its measured body, a kind that cannot says why, a placement that cannot be swapped has a hash, and the soul rules (soul_errors: one of the 36, one soul per can_kill family, a custom kind has its base's soul, soul_exempt has a reason). Counts the gates
whose opens is null (not traced) and those traced as guarding nothing. A gate with a barrier and held false
must be a gate and name what it opens: one that is marked "needs fixing" is listed as UNBUILT (the randomizer leaves it out
like a held gate) and any other is an error. Prints one line per error and a count. Exit 0 when the
count is 0, 1 otherwise. The schemas are standard JSON Schema 2020-12; this script checks the part
of it they use by itself, so it needs no package.
"""
import argparse
import json
import os
import re
import sys

FILES = ["enemy_kinds", "enemy_placements", "gates"]


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


TYPES = {"object": dict, "array": list, "string": str, "boolean": bool, "null": type(None)}


def is_type(v, t):
    if t == "number":
        return isinstance(v, (int, float)) and not isinstance(v, bool)
    if t == "integer":
        return isinstance(v, int) and not isinstance(v, bool)
    return isinstance(v, TYPES[t])


def validate(v, s, root, where, out):
    """The part of JSON Schema 2020-12 the three schemas use, so the check needs no package.
    An unknown keyword is an error, so a schema can never ask for more than this checks."""
    known = {"$schema", "$defs", "title", "description", "$ref", "type", "enum", "const", "required", "properties", "additionalProperties",
             "propertyNames", "items", "minItems", "maxItems", "uniqueItems", "pattern", "minLength", "minimum", "maximum", "exclusiveMinimum",
             "anyOf", "allOf", "if", "then"}
    for k in s:
        if k not in known:
            out.append((where, "the schema uses %s, which this checker does not know" % k))
    if "$ref" in s:
        t = root
        for part in s["$ref"].lstrip("#/").split("/"):
            t = t[part]
        validate(v, t, root, where, out)
    if "type" in s:
        ts = s["type"] if isinstance(s["type"], list) else [s["type"]]
        if not any(is_type(v, t) for t in ts):
            out.append((where, "is %s, wanted %s" % (type(v).__name__, " or ".join(ts))))
            return
    if "enum" in s and v not in s["enum"]:
        out.append((where, "%r is not one of %r" % (v, s["enum"])))
    if "const" in s and v != s["const"]:
        out.append((where, "%r is not %r" % (v, s["const"])))
    if isinstance(v, str):
        if "pattern" in s and not re.search(s["pattern"], v):
            out.append((where, "%r does not match %s" % (v, s["pattern"])))
        if len(v) < s.get("minLength", 0):
            out.append((where, "is shorter than %d" % s["minLength"]))
    if is_type(v, "number"):
        if "minimum" in s and v < s["minimum"]:
            out.append((where, "%r is under %r" % (v, s["minimum"])))
        if "maximum" in s and v > s["maximum"]:
            out.append((where, "%r is over %r" % (v, s["maximum"])))
        if "exclusiveMinimum" in s and v <= s["exclusiveMinimum"]:
            out.append((where, "%r is not over %r" % (v, s["exclusiveMinimum"])))
    if isinstance(v, list):
        if len(v) < s.get("minItems", 0) or len(v) > s.get("maxItems", len(v)):
            out.append((where, "has %d items" % len(v)))
        if s.get("uniqueItems") and len({json.dumps(x, sort_keys=True) for x in v}) != len(v):
            out.append((where, "has a repeated item"))
        if "items" in s:
            for i, x in enumerate(v):
                validate(x, s["items"], root, "%s/%d" % (where, i), out)
    if isinstance(v, dict):
        for k in s.get("required", []):
            if k not in v:
                out.append((where, "has no %s" % k))
        props = s.get("properties", {})
        extra = s.get("additionalProperties", True)
        for k, x in v.items():
            if "propertyNames" in s:
                validate(k, s["propertyNames"], root, "%s/%s (the name)" % (where, k), out)
            if k in props:
                validate(x, props[k], root, "%s/%s" % (where, k), out)
            elif extra is False:
                out.append((where, "has a field the spec does not have: %s" % k))
            elif isinstance(extra, dict):
                validate(x, extra, root, "%s/%s" % (where, k), out)
    for sub in s.get("allOf", []):
        validate(v, sub, root, where, out)
    if "anyOf" in s:
        tries = []
        for sub in s["anyOf"]:
            t = []
            validate(v, sub, root, where, t)
            tries.append(t)
        if all(tries):
            out.append((where, "fits none of the allowed forms"))
    if "if" in s:
        t = []
        validate(v, s["if"], root, where, t)
        if not t and "then" in s:
            validate(v, s["then"], root, where, out)


REGION = 3.0
AIR_DROP = 0.6
LANDS = ("flies", "walks", "hops", "hangs", "swims")


def roomy(space, needs, scale):
    """True when a measured space holds a kind's needs; an unknown on either side is not a fit."""
    for f in ("clear_radius", "headroom"):
        if space.get(f) is None or needs.get(f) is None or space[f] < needs[f] * scale:
            return False
    return True


def fits(kind, spot, scale=1.0):
    """The fit rule: an offered anchor of the kind's with enough space, or else the nearest open place."""
    if not isinstance(spot, dict) or not kind.get("needs") or not kind.get("anchors"):
        return False
    offers = list(spot.get("offers") or [])
    n = spot.get("nearest_open")
    if n and n.get("distance", 0) <= REGION + 1e-6:
        offers.append(n)
    if not any(o.get("anchor") in kind["anchors"] and roomy(o, kind["needs"], scale) for o in offers):
        return False
    wet = any(o.get("anchor") in ("water_surface", "underwater") for o in spot.get("offers") or [])
    drop = spot.get("floor_drop")
    if drop is not None and drop > AIR_DROP and not wet and kind.get("movement") not in LANDS:
        return False
    if kind.get("enters_voids") is True and spot.get("has_voids") is True:
        return False
    if kind.get("enters_water") is True and spot.get("water_near") is True:
        return False
    return True


def self_fit(kinds, places):
    """The game's own placements are the answer key: each ordinary enemy must fit where the game put it."""
    out = []
    for p in places:
        if not isinstance(p, dict) or p.get("scope") != "enemy" or p.get("kind") not in kinds:
            continue
        if not fits(kinds[p["kind"]], p.get("spot"), p.get("scale") or 1.0):
            out.append("%s %s (%s room %s)" % (p.get("id"), p.get("kind"), p.get("map"), p.get("room")))
    return out


def world_regions(world_dir):
    names = set()
    for base, _dirs, files in os.walk(world_dir):
        for fn in files:
            if fn.endswith(".json"):
                with open(os.path.join(base, fn), encoding="utf-8") as f:
                    names.update(re.findall(r'^\s*"region_name"\s*:\s*"([^"]+)"', f.read(), re.M))
    return names


NAME_FILES = ("locations.json", "pots_catalog.json", "pots_remake.json", "rocks_catalog.json")


def catalog_names(data_dir):
    """Names of locations.json, pots_catalog.json, pots_remake.json and rocks_catalog.json: DATA, else the repo's data folder."""
    repo = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")
    names = set()
    for fn in NAME_FILES:
        path = next((p for p in (os.path.join(data_dir, fn), os.path.join(repo, fn)) if os.path.exists(p)), None)
        if path is None:
            raise SystemExit("--insanity: %s is in neither %s nor %s" % (fn, data_dir, repo))
        names.update(x["name"] for x in load(path)["locations"])
    return names


def insanity_errors(places, kinds, data_dir):
    """Enemy Insanity names (drop.location): used by two actors, in a location, pot, crate or rock catalog, or on a placement with no
    region (a null item_spot is a row left out, not an error), a vanilla kind with no can_kill (kinds None: an error) or a name that is not "<region> Enemy <n>". Rows that share one hash (the age pair) share one name."""
    out = []
    catalog = catalog_names(data_dir)
    owner = {}
    for p in places:
        if not isinstance(p, dict):
            continue
        name = (p.get("drop") or {}).get("location")
        if not name:
            continue
        i = p.get("id")
        if name in owner and owner[name] != p.get("hash"):
            out.append("enemy_placements.json %s: name %s is also used by hash %s" % (i, name, owner[name]))
        owner.setdefault(name, p.get("hash"))
        if name in catalog:
            out.append("enemy_placements.json %s: name %s is the name of a location, pot, crate or rock" % (i, name))
        if not p.get("region"):
            out.append("enemy_placements.json %s: has the name %s but no region" % (i, name))
        if kinds is None:
            out.append("enemy_placements.json %s: has the name %s but there is no enemy_kinds.json to read can_kill from" % (i, name))
        elif not (kinds.get(p.get("kind")) or {}).get("can_kill"):
            out.append("enemy_placements.json %s: has the name %s but its kind %s has no can_kill" % (i, name, p.get("kind")))
        if p.get("region") and not re.fullmatch(re.escape(p["region"]) + r" Enemy [1-9][0-9]*", name):
            out.append("enemy_placements.json %s: name %s is not '<region> Enemy <n>' for region %s" % (i, name, p["region"]))
    print("insanity: %d names checked, %d errors" % (len(owner), len(out)))
    return out


SOULS = frozenset("""Anubis Armos Beamos Biri Bubble Dark_Link Dead_Hand Deku_Baba Dinolfos Dodongo Flare_Dancer Floormaster Freezard
Gerudo Gohma_Larvae Guay Iron_Knuckle Keese Leever Like_Like Lizalfos Moblin Octorok Peahat Poe ReDead Shabom Shell_Blade
Skull_Kid Skulltula Spike Stalchild Stalfos Stinger Tailpasaran Tektite Torch_Slug Wallmaster Wolfos""".split())


def soul_errors(kinds, places=None):
    """Enemy Souls: a soul is one of the 39; one can_kill family has one soul; a custom kind has its base's soul;
    a placeable kind is not soul_exempt; soul_exempt (on a kind or a placement) says why."""
    out = []
    family = {}
    for k, v in kinds.items():
        if not isinstance(v, dict):
            continue
        s = v.get("soul")
        if s is not None and s not in SOULS:
            out.append("enemy_kinds.json %s: soul %s is not one of the %d souls" % (k, s, len(SOULS)))
        if v.get("can_kill") and v.get("soul_exempt") is not True:
            family.setdefault(v["can_kill"], {}).setdefault(s if s is not None else "null", []).append(k)
        if v.get("can_be_hand_placed") is True and v.get("soul_exempt") is True:
            out.append("enemy_kinds.json %s: can_be_hand_placed is true while soul_exempt is true" % k)
        b = kinds.get(v.get("base")) if v.get("source") == "custom" else None
        if isinstance(b, dict) and b.get("soul") != s:
            out.append("enemy_kinds.json %s: soul %s is not its base %s's soul %s" % (k, s, v["base"], b.get("soul")))
    for c, by in family.items():
        if len(by) > 1:
            out.append("enemy_kinds.json: can_kill %s has two souls: %s" % (c, ", ".join("%s (%s)" % (s, "/".join(ks)) for s, ks in sorted(by.items()))))
    for name, rows in (("enemy_kinds.json", kinds.items() if isinstance(kinds, dict) else []), ("enemy_placements.json", [(p.get("id"), p) for p in places or [] if isinstance(p, dict)])):
        for i, v in rows:
            if isinstance(v, dict) and v.get("soul_exempt") is True and not str(v.get("soul_exempt_reason") or "").strip():
                out.append("%s %s: soul_exempt without a soul_exempt_reason" % (name, i))
    return out


def unbuilt(gates):
    """The gates with a barrier that is not held that are no gate or whose opens names nothing: the logic cannot account for them."""
    out = []
    for g, v in gates.items():
        b = v.get("barrier") if isinstance(v, dict) else None
        if not isinstance(b, dict) or b.get("held") is not False:
            continue
        o = v.get("opens")
        if v.get("is_gate") is False or not isinstance(o, dict) or not any(o.get(f) for f in ("locations", "exits", "entries")):
            out.append(g)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data"))
    ap.add_argument("--world", default=None, help="the logic world folder (default: DATA/logic/World, else the repo's data/logic/World)")
    ap.add_argument("--insanity", action="store_true", help="also check the Enemy Insanity names (drop.location) of the placements")
    ap.add_argument("--fit", action="store_true", help="list each ordinary enemy that does not fit its own kind at its own spot")
    args = ap.parse_args()
    errors = []
    docs = {}
    for name in FILES:
        path = os.path.join(args.data, name + ".json")
        schema = load(os.path.join(args.data, "schemas", name + ".schema.json"))
        if not os.path.exists(path):
            print("skip  %s.json (not there yet)" % name)
            continue
        docs[name] = load(path)
        found = []
        validate(docs[name], schema, schema, "", found)
        for where, what in found:
            errors.append("%s.json at %s: %s" % (name, where or "(top)", what))
        print("read  %s.json: %d entries, %d schema errors" % (name, len(docs[name]), len(found)))
    kinds = docs.get("enemy_kinds")
    places = docs.get("enemy_placements")
    gates = docs.get("gates")
    if kinds is not None:
        for k, v in kinds.items():
            if isinstance(v, dict) and v.get("base") and v["base"] not in kinds:
                errors.append("enemy_kinds.json %s: base %s is not a kind" % (k, v["base"]))
            body, need = (v.get("body"), v.get("needs")) if isinstance(v, dict) else (None, None)
            if isinstance(body, dict) and isinstance(need, dict):
                tall = body.get("height", 0) + body.get("rise", 0)
                if need.get("clear_radius") is not None and need["clear_radius"] + 1e-6 < body.get("radius", 0):
                    errors.append("enemy_kinds.json %s: needs a clear_radius below its body's radius %s" % (k, body.get("radius")))
                if need.get("headroom") is not None and need["headroom"] + 1e-6 < tall:
                    errors.append("enemy_kinds.json %s: needs a headroom below its body's height and rise %.3f" % (k, tall))
            rand = v.get("can_be_randomly_placed") if isinstance(v, dict) else None
            hand = v.get("can_be_hand_placed") if isinstance(v, dict) else None
            if rand is True and hand is not True:
                errors.append("enemy_kinds.json %s: can_be_randomly_placed is true but can_be_hand_placed is not true" % k)
            if rand is True:
                needs = v.get("needs") or {}
                if not v.get("anchors") or needs.get("clear_radius") is None or needs.get("headroom") is None:
                    errors.append("enemy_kinds.json %s: can be randomly placed but has no anchors or needs, so it fits nowhere" % k)
            if hand is False and not str(v.get("cannot_be_placed_reason") or "").strip():
                errors.append("enemy_kinds.json %s: cannot be hand-placed with no reason" % k)
        drawn = [k for k, v in kinds.items() if isinstance(v, dict) and v.get("can_be_randomly_placed") is True]
        hand_ok = [k for k, v in kinds.items() if isinstance(v, dict) and v.get("can_be_hand_placed") is True]
        print("can_be_randomly_placed: %d, can_be_hand_placed: %d of %d kinds" % (len(drawn), len(hand_ok), len(kinds)))
        errors.extend(soul_errors(kinds, places))
    ids = set()
    regions = None
    if places is not None and any(isinstance(p, dict) and p.get("region") for p in places):
        cands = [args.world] if args.world else [os.path.join(args.data, "logic", "World"),
                                                 os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data", "logic", "World")]
        found_dir = next((c for c in cands if c and os.path.isdir(c)), None)
        if found_dir is None:
            errors.append("enemy_placements.json has regions but no logic world folder was found (use --world)")
        else:
            regions = world_regions(found_dir)
            print("regions: %d logic world regions read from %s" % (len(regions), os.path.normpath(found_dir)))
    if places is not None:
        for p in places:
            if not isinstance(p, dict):
                continue
            i = p.get("id")
            if i in ids:
                errors.append("enemy_placements.json: id %s occurs twice" % i)
            ids.add(i)
            if p.get("source") == "vanilla" and p.get("can_be_swapped") is False and not p.get("hash"):
                errors.append("enemy_placements.json %s: cannot be swapped but has no hash, so the randomizer cannot find it" % i)
            if kinds is not None and p.get("kind") not in kinds:
                errors.append("enemy_placements.json %s: kind %s is not in enemy_kinds.json" % (i, p.get("kind")))
            if regions is not None and p.get("region") and p["region"] not in regions:
                errors.append("enemy_placements.json %s: region %s is not a region of the logic world" % (i, p["region"]))
            for a in p.get("attachments") or []:
                if gates is not None and a.get("type") in ("gate", "counter") and a.get("ref") not in gates:
                    errors.append("enemy_placements.json %s: attachment names gate %s, not in gates.json" % (i, a.get("ref")))
    if gates is not None:
        opens = [v.get("opens") for v in gates.values() if isinstance(v, dict)]
        untraced = sum(1 for o in opens if o is None)
        nothing = sum(1 for o in opens if isinstance(o, dict) and not any(o.get(f) for f in ("locations", "exits", "entries")))
        print("gates: %d not traced (opens null), %d traced as guarding nothing, %d name what they open" % (untraced, nothing, len(opens) - untraced - nothing))
    if gates is not None:
        for g in unbuilt(gates):
            why = str(gates[g].get("guards_cannot_be_swapped_reason") or "")
            if gates[g].get("guards_can_be_swapped") is False and why.startswith("needs fixing"):
                print("UNBUILT gates.json %s: has a barrier with held false but opens names nothing, so it is left out (%s)" % (g, why))
            else:
                errors.append("gates.json %s: has a barrier with held false but opens names nothing, and is not marked needs fixing" % g)
    if gates is not None and places is not None:
        by_id = {p.get("id"): p for p in places if isinstance(p, dict)}
        for g, v in gates.items():
            if not isinstance(v, dict):
                continue
            for w in v.get("watches") or []:
                if w.get("placement") not in ids:
                    errors.append("gates.json %s: watches placement %s, not in enemy_placements.json" % (g, w.get("placement")))
            if g.startswith("extra/gate_") and isinstance(v.get("barrier"), dict):
                b = v["barrier"]
                gk = b.get("guard_kind")
                mk = b.get("more_kind")
                if gk is None and b.get("spot") is None:
                    errors.append("gates.json %s: guard_kind is null and barrier.spot is missing" % g)
                for j, w in enumerate(v.get("watches") or []):
                    pid = w.get("placement") or ""
                    if gk is None:
                        if pid.startswith("extra/gate/"):
                            errors.append("gates.json %s: guard_kind is null but watches synthetic placement %s" % (g, pid))
                    elif pid.startswith("extra/gate/"):
                        want = gk if (j == 0 or not mk) else mk
                        p = by_id.get(pid)
                        if p is not None and p.get("kind") != want:
                            errors.append("gates.json %s: watched %s has kind %s, expected %s from barrier" % (g, pid, p.get("kind"), want))
    if kinds is not None and places is not None:
        misfits = self_fit(kinds, places)
        for m in misfits if "--fit" in sys.argv else []:
            print("MISFIT " + m)
        print("self-fit: %d ordinary enemies do not fit their own kind at their own spot (--fit lists them)" % len(misfits))
    if args.insanity:
        if places is None:
            errors.append("--insanity: enemy_placements.json is not in %s" % args.data)
        elif kinds is None:
            errors.append("--insanity: enemy_kinds.json is not in %s, so the can_kill rule cannot be checked" % args.data)
        else:
            errors.extend(insanity_errors(places, kinds, args.data))
    for e in errors:
        print("ERROR " + e)
    print("check_enemy_data: %d errors" % len(errors))
    return 0 if not errors else 1


if __name__ == "__main__":
    sys.exit(main())
