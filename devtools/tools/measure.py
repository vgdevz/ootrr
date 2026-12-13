"""Measures how often ootrr-devtools's `spot` judges wrongly against the game-measured truth set of the old collision reader.

    python -I -u devtools/tools/measure.py --truth truth.json --sample 300
    python -I -u devtools/tools/measure.py --truth truth.json --all --out result.json

The truth set (truth.json) holds points where the game itself showed that Link stood (verdict_truth "good") or should not stand ("bad"),
with a strength: strong and good are the core, single and data are weaker. Every point is asked to `spot`, and a good point that is
refused is a false refusal, counted like the old script (measure.py of the collision reader) did:

    INSIDE         spot refuses with "inside or under something solid"
    IN THE AIR     "no ground there", with a floor under the point within --reach
    NOTHING BELOW  "no ground there", with no floor under the point within --reach
    OTHER          any other refusal (too steep, an edge, an actor in the way, ...); the old reader had no such verdict
    ERROR          the exe did not answer for the point (counted as no verdict)

Each rate is counted per point, per map and per 5-unit cluster of a map (a cluster counts when any of its points got the verdict), with
the Wilson 95% upper end of the cluster share. The old numbers are INSIDE 6/231 = 2.6%, IN THE AIR 0/231, NOTHING BELOW 0/231 (core good
points, clusters, unchecked maps). The old reader's "warp mode" first dropped the point to a floor up to 2.5 below it: this script does
the same with `spot --drop 2.5` when the exe has that option, and always reports the point as given ("raw").

It reads game files through the exe (OOTRR_ROMFS or --game). It writes only --out, through a temp file.
"""
import argparse
import collections
import json
import math
import os
import random
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

T0 = time.monotonic()
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILDS = os.path.join(os.path.dirname(os.path.dirname(ROOT)), "builds").replace("\\", "/")
CORE = ("strong", "good")
THREE = ("INSIDE", "IN THE AIR", "NOTHING BELOW")
VERDICTS = THREE + ("OTHER", "ERROR")
CLUSTER = 5.0
Z = 1.959964
DROP = 2.5
OLD = {"INSIDE": "6/231 = 2.6%", "IN THE AIR": "0/231 = 0.0%", "NOTHING BELOW": "0/231 = 0.0%"}


def say(text):
    print(f"[{time.monotonic() - T0:7.1f}] {text}", flush=True)


def newest_exe():
    found = []
    try:
        for name in os.listdir(BUILDS):
            path = f"{BUILDS}/{name}/ootrr-devtools.exe"
            if name.endswith("_devtools-main") and os.path.isfile(path):
                found.append((name, path))
    except OSError:
        return None
    return sorted(found)[-1][1] if found else None


class Exe:
    def __init__(self, path, game, any_floor=False):
        self.path = path
        self.extra = ["--any-floor"] if any_floor else []
        self.env = dict(os.environ)
        self.game = game
        text = self.run(["help", "spot"], parse=False)
        self.has_file = "--file" in text
        self.has_drop = "--drop" in text

    def run(self, args, parse=True):
        cmd = [self.path] + args + (["--game", self.game] if self.game else [])
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", env=self.env, timeout=600)
        if not parse:
            return r.stdout + r.stderr
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            return {"error": f"exit {r.returncode}: {(r.stdout + r.stderr).strip()[:200]}"}


def game_map(t):
    return t.get("game_map") or t["map"]


def point_args(t):
    return [game_map(t), repr(float(t["x"])), repr(float(t["y"])), repr(float(t["z"]))]


def one_answer(exe, t, drop):
    a = exe.run(["spot"] + point_args(t) + exe.extra + (["--drop", str(DROP)] if drop else []))
    if "error" in a and "places" not in a:
        return {"fits": None, "error": str(a["error"])[:200]}
    return from_answer(a)


def from_answer(a):
    places = a.get("places") or []
    refused = a.get("refused") or []
    if isinstance(refused, dict):
        refused = [refused]
    if places or a.get("fits") is True:
        return {"fits": True, "why": ""}
    why = ""
    if refused and isinstance(refused[0], dict):
        why = str(refused[0].get("why", ""))
    elif refused:
        why = str(refused[0])
    return {"fits": False, "why": why}


def file_answers(exe, items, drop):
    out = {}
    by_map = collections.defaultdict(list)
    for i, t in items:
        by_map[game_map(t)].append((i, t))
    for m, rows in by_map.items():
        for k in range(0, len(rows), 500):
            chunk = rows[k:k + 500]
            fd, tmp = tempfile.mkstemp(suffix=".json", prefix="measure-points-")
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump([{"map": game_map(t), "x": t["x"], "y": t["y"], "z": t["z"]} for _, t in chunk], f)
            try:
                a = exe.run(["spot", "--file", tmp] + exe.extra + (["--drop", str(DROP)] if drop else []))
            finally:
                os.remove(tmp)
            answers = a.get("answers")
            if not isinstance(answers, list) or len(answers) != len(chunk):
                for i, _ in chunk:
                    out[i] = {"fits": None, "error": str(a.get("error", "no answers for the file"))[:200]}
                continue
            for (i, _), ans in zip(chunk, answers):
                out[i] = from_answer(ans)
    return out


def classify(exe, t, r, reach):
    if r["fits"] is None:
        return "ERROR"
    if r["fits"]:
        return "FITS"
    why = r["why"]
    if "inside" in why:
        return "INSIDE"
    if why == "no ground there":
        f = exe.run(["floor"] + point_args(t) + ["--reach", str(reach)])
        below = [x for x in f.get("floors", []) if x.get("side") == "floor" and x.get("above", 1) <= 0.0]
        if "floors" not in f:
            return "ERROR"
        return "IN THE AIR" if below else "NOTHING BELOW"
    return "OTHER"


def wilson_upper(k, n):
    if not n:
        return float("nan")
    p = k / n
    return min(1.0, (p + Z * Z / (2 * n) + Z * math.sqrt(p * (1 - p) / n + Z * Z / (4 * n * n))) / (1 + Z * Z / n))


def clusters(rows):
    found = collections.defaultdict(list)
    out = []
    for r in sorted(rows, key=lambda r: (r["map"], r["at"])):
        for lead, got in found[r["map"]]:
            if math.dist(lead, r["at"]) <= CLUSTER:
                got.append(r)
                break
        else:
            got = [r]
            found[r["map"]].append((r["at"], got))
            out.append(got)
    return out


def rate(rows, verdict):
    cl = clusters(rows)
    hit = [r for r in rows if r["verdict"] == verdict]
    c = sum(any(x["verdict"] == verdict for x in g) for g in cl)
    return {"points": len(hit), "points_of": len(rows), "maps": len({r["map"] for r in hit}), "maps_of": len({r["map"] for r in rows}),
            "clusters": c, "clusters_of": len(cl), "cluster_share": c / len(cl) if cl else None,
            "upper95": wilson_upper(c, len(cl)) if cl else None}


def pct(x):
    return "  n/a" if x is None or x != x else f"{100 * x:4.1f}%"


def table(result):
    lines = [f"exe {result['exe']}  | truth good points asked: {result['asked_good']} (core {result['asked_core']}) | "
             f"bad points asked: {result['asked_bad']} | seed {result['seed']} | sample {result['sample']}"]
    lines.append(f"{'mode':5} {'group':10} {'verdict':14} {'points':>11} {'maps':>9} {'clusters':>12} {'share':>6} {'95% up':>7}  old (core, clusters)")
    for mode, groups in result["rates"].items():
        for group, verdicts in groups.items():
            for v, r in verdicts.items():
                old = OLD.get(v, "") if group == "core" else ""
                lines.append(f"{mode:5} {group:10} {v:14} {r['points']:>4}/{r['points_of']:<6} {r['maps']:>3}/{r['maps_of']:<5} "
                             f"{r['clusters']:>5}/{r['clusters_of']:<6} {pct(r['cluster_share'])} {pct(r['upper95'])}  {old}")
    for mode, b in result["bad"].items():
        lines.append(f"{mode:5} bad points the map says fit: {b['fits']}/{b['asked']} (no old rate)")
    lines.append("a point that fits is right; every refusal of a truth-good point is a false refusal; OTHER and ERROR are listed apart")
    return "\n".join(lines)


def write_json(path, obj):
    fd, tmp = tempfile.mkstemp(suffix=".tmp", dir=os.path.dirname(os.path.abspath(path)) or ".")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(obj, f, indent=1)
    os.replace(tmp, path)


def main(argv):
    ap = argparse.ArgumentParser(description="Score ootrr-devtools spot against the game-measured truth set.")
    ap.add_argument("--exe", help="ootrr-devtools.exe (default: the newest builds/*_devtools-main one beside the worktrees folder)")
    ap.add_argument("--game", help="game folder or package (default: OOTRR_ROMFS)")
    ap.add_argument("--truth", required=True, help="truth.json of the old collision reader")
    ap.add_argument("--sample", type=int, default=300, help="points drawn at random from the truth set (default 300)")
    ap.add_argument("--all", action="store_true", help="every truth point instead of a sample")
    ap.add_argument("--seed", type=int, default=41)
    ap.add_argument("--reach", type=float, default=5.0, help="how far below a refused point a floor still makes it IN THE AIR (default 5)")
    ap.add_argument("--any-floor", action="store_true", help="pass --any-floor to spot (floors off the walk mesh count too)")
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--out", default="measure-result.json")
    a = ap.parse_args(argv)

    exe_path = a.exe or newest_exe()
    if not exe_path or not os.path.isfile(exe_path):
        say(f"no ootrr-devtools.exe found ({exe_path}); nothing measured")
        return 2
    if not os.path.isfile(a.truth):
        say(f"truth file missing: {a.truth}; nothing measured")
        return 2
    try:
        with open(a.truth, encoding="utf-8") as f:
            truth = json.load(f)
        assert isinstance(truth, list) and truth
    except (OSError, ValueError, AssertionError) as e:
        say(f"truth file unreadable: {type(e).__name__}: {e}; nothing measured")
        return 2
    say(f"truth: {len(truth)} points on {len({t['map'] for t in truth})} maps")

    exe = Exe(exe_path, a.game, a.any_floor)
    say(f"exe {exe_path}: spot --file {'yes' if exe.has_file else 'no (one spot per point)'}, spot --drop {'yes' if exe.has_drop else 'no (raw only)'}")

    items = list(enumerate(truth))
    if not a.all and a.sample < len(items):
        items = sorted(random.Random(a.seed).sample(items, a.sample))
    say(f"asking {len(items)} points")

    modes = [("raw", False)] + ([("warp", True)] if exe.has_drop else [])
    rows = {m: [] for m, _ in modes}
    for mode, drop in modes:
        if exe.has_file:
            answers = file_answers(exe, items, drop)
        else:
            with ThreadPoolExecutor(a.workers) as ex:
                got = list(ex.map(lambda it: one_answer(exe, it[1], drop), items))
            answers = {i: r for (i, _), r in zip(items, got)}
        say(f"{mode}: {len(answers)} answers")
        todo = [(i, t) for i, t in items]
        with ThreadPoolExecutor(a.workers) as ex:
            verdicts = list(ex.map(lambda it: classify(exe, it[1], answers[it[0]], a.reach), todo))
        for (i, t), v in zip(todo, verdicts):
            rows[mode].append({"i": i, "map": t["map"], "at": [t["x"], t["y"], t["z"]], "truth": t["verdict_truth"], "strength": t["strength"],
                               "kind": t.get("kind"), "verdict": v, "why": answers[i].get("why") or answers[i].get("error", "")})
        say(f"{mode}: " + ", ".join(f"{k} {n}" for k, n in collections.Counter(r["verdict"] for r in rows[mode]).most_common()))

    rates = {}
    bad = {}
    for mode, rs in rows.items():
        good = [r for r in rs if r["truth"] == "good"]
        groups = {"core": [r for r in good if r["strength"] in CORE], "single": [r for r in good if r["strength"] == "single"],
                  "data": [r for r in good if r["strength"] == "data"]}
        rates[mode] = {g: {v: rate(part, v) for v in VERDICTS} for g, part in groups.items()}
        b = [r for r in rs if r["truth"] == "bad"]
        bad[mode] = {"asked": len(b), "fits": sum(r["verdict"] == "FITS" for r in b)}
    result = {"exe": exe_path, "truth": a.truth, "seed": a.seed, "sample": "all" if a.all else len(items), "reach": a.reach,
              "spot_file": exe.has_file, "spot_drop": exe.has_drop, "old": OLD,
              "asked_good": sum(t["verdict_truth"] == "good" for _, t in items),
              "asked_core": sum(t["verdict_truth"] == "good" and t["strength"] in CORE for _, t in items),
              "asked_bad": sum(t["verdict_truth"] == "bad" for _, t in items), "rates": rates, "bad": bad, "rows": rows}
    write_json(a.out, result)
    say(f"wrote {a.out}")
    print(table(result), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
