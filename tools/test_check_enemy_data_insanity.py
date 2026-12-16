"""Tests for the --insanity rules of tools/check_enemy_data.py: one case per error line, and the flag's own handling.

    python -I tools/test_check_enemy_data_insanity.py
"""
import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import check_enemy_data as C  # noqa: E402

DATA = os.path.join(HERE, "..", "data")
KINDS = {"Enemy_A": {"can_kill": "kills"}, "Enemy_B": {"can_kill": None}}


def pl(pid, name, h=None, region="R", item=True, kind="Enemy_A"):
    r = {"id": pid, "hash": h or pid, "kind": kind, "drop": {"location": name}}
    if region:
        r["region"] = region
    if item:
        r["item_spot"] = {"pos": [0.0, 0.0, 0.0]}
    return r


def errors(places, kinds=KINDS):
    with contextlib.redirect_stdout(io.StringIO()):
        return C.insanity_errors(places, kinds, DATA)


class Rules(unittest.TestCase):
    def test_clean(self):
        self.assertEqual(errors([pl("a", "R Enemy 1"), pl("b", "R Enemy 2")]), [])

    def test_age_pair_shares_one_name(self):
        self.assertEqual(errors([pl("a", "R Enemy 1", h="h"), pl("b", "R Enemy 1", h="h")]), [])

    def test_rule1_name_used_by_two_actors(self):
        e = errors([pl("a", "R Enemy 1"), pl("b", "R Enemy 1")])
        self.assertEqual(len(e), 1)
        self.assertIn("also used by hash", e[0])

    def test_rule2_name_of_a_catalog_entry(self):
        with open(os.path.join(DATA, "locations.json"), encoding="utf-8") as f:
            taken = json.load(f)["locations"][0]["name"]
        e = errors([pl("a", taken)])
        self.assertTrue(any("name of a location, pot, crate or rock" in x for x in e), e)

    def test_rule3_no_region(self):
        e = errors([pl("a", "R Enemy 1", region=None)])
        self.assertEqual(len(e), 1)
        self.assertIn("no region", e[0])

    def test_named_row_with_null_item_spot_passes(self):
        self.assertEqual(errors([pl("a", "R Enemy 1", item=False)]), [])

    def test_rule4_kind_without_can_kill(self):
        e = errors([pl("a", "R Enemy 1", kind="Enemy_B")])
        self.assertEqual(len(e), 1)
        self.assertIn("no can_kill", e[0])

    def test_rule4_unknown_kind(self):
        e = errors([pl("a", "R Enemy 1", kind="Enemy_Z")])
        self.assertIn("no can_kill", e[0])

    def test_rule4_is_an_error_when_the_kinds_file_is_missing(self):
        e = errors([pl("a", "R Enemy 1")], None)
        self.assertEqual(len(e), 1)
        self.assertIn("no enemy_kinds.json", e[0])

    def test_rule5_name_does_not_follow_the_region(self):
        e = errors([pl("a", "Other Enemy 1")])
        self.assertEqual(len(e), 1)
        self.assertIn("is not '<region> Enemy <n>'", e[0])
        self.assertTrue(errors([pl("a", "R Enemy 0")]))
        self.assertTrue(errors([pl("a", "R Enemy x")]))

    def test_unnamed_rows_are_not_checked(self):
        self.assertEqual(errors([{"id": "a", "hash": "a", "kind": "Enemy_B"}]), [])


class Flag(unittest.TestCase):
    def run_main(self, argv, files):
        d = tempfile.mkdtemp()
        try:
            shutil.copytree(os.path.join(DATA, "schemas"), os.path.join(d, "schemas"))
            for name, doc in files.items():
                with open(os.path.join(d, name + ".json"), "w", encoding="utf-8") as f:
                    json.dump(doc, f)
            old = sys.argv
            sys.argv = ["check_enemy_data.py", "--data", d] + argv
            out = io.StringIO()
            try:
                with contextlib.redirect_stdout(out):
                    code = C.main()
            finally:
                sys.argv = old
            return code, out.getvalue()
        finally:
            shutil.rmtree(d)

    def test_missing_kinds_file_is_an_error_with_the_flag(self):
        code, out = self.run_main(["--insanity"], {"enemy_placements": [pl("a", "R Enemy 1")]})
        self.assertEqual(code, 1)
        self.assertIn("ERROR --insanity: enemy_kinds.json is not in", out)

    def test_missing_placements_file_is_an_error_with_the_flag(self):
        code, out = self.run_main(["--insanity"], {"enemy_kinds": {}})
        self.assertEqual(code, 1)
        self.assertIn("ERROR --insanity: enemy_placements.json is not in", out)

    def test_without_the_flag_the_rules_do_not_run(self):
        code, out = self.run_main([], {"enemy_placements": [pl("a", "R Enemy 1")]})
        self.assertNotIn("--insanity", out)
        self.assertNotIn("insanity:", out)


if __name__ == "__main__":
    unittest.main()
