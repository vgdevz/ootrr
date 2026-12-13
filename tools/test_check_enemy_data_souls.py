"""Tests of the Enemy Souls rules of check_enemy_data.py.

    python -I tools/test_check_enemy_data_souls.py
"""
import importlib.util
import json
import os
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("check_enemy_data", os.path.join(HERE, "check_enemy_data.py"))
chk = importlib.util.module_from_spec(spec)
spec.loader.exec_module(chk)


def kind(soul, can_kill=None, source="vanilla", base=None):
    return {"soul": soul, "can_kill": can_kill, "source": source, "base": base}


def real():
    with open(os.path.join(HERE, "..", "data", "enemy_kinds.json"), encoding="utf-8") as f:
        return json.load(f)


class SoulRules(unittest.TestCase):
    def test_good_records_pass(self):
        k = {"A": kind("Keese", "can_kill_keese"), "B": kind("Keese", "can_kill_keese"), "C": kind("Keese", None, "custom", "A"), "D": kind(None)}
        self.assertEqual(chk.soul_errors(k, [{"id": "p", "soul_exempt": True, "soul_exempt_reason": "tool"}]), [])

    def test_a_can_kill_family_with_two_souls_fails(self):
        k = {"A": kind("Keese", "can_kill_x"), "B": kind("Tektite", "can_kill_x")}
        e = chk.soul_errors(k)
        self.assertEqual(len(e), 1)
        self.assertIn("can_kill_x has two souls", e[0])

    def test_a_can_kill_family_mixing_soul_and_null_fails(self):
        k = {"A": kind("Guay", "can_kill_guay"), "B": kind(None, "can_kill_guay")}
        e = chk.soul_errors(k)
        self.assertEqual(len(e), 1)
        self.assertIn("can_kill_guay has two souls", e[0])

    def test_a_placeable_kind_that_is_soul_exempt_fails(self):
        k = {"A": dict(kind(None), can_be_randomly_placed=True, can_be_hand_placed=True, soul_exempt=True, soul_exempt_reason="ending only")}
        e = chk.soul_errors(k)
        self.assertEqual(len(e), 1)
        self.assertIn("can_be_hand_placed is true while soul_exempt is true", e[0])

    def test_a_custom_kind_with_another_soul_than_its_base_fails(self):
        for s in ("Tektite", None):
            k = {"A": kind("Keese"), "B": kind(s, None, "custom", "A")}
            e = chk.soul_errors(k)
            self.assertEqual(len(e), 1, s)
            self.assertIn("is not its base", e[0])

    def test_soul_exempt_without_a_reason_fails_on_a_kind_and_on_a_placement(self):
        for bad in ({}, {"soul_exempt_reason": " "}, {"soul_exempt_reason": None}):
            k = {"A": dict(kind("Keese"), soul_exempt=True, **bad)}
            e = chk.soul_errors(k, [dict({"id": "p", "soul_exempt": True}, **bad)])
            self.assertEqual(len(e), 2, bad)
            self.assertTrue(all("without a soul_exempt_reason" in x for x in e))

    def test_a_soul_outside_the_39_fails(self):
        e = chk.soul_errors({"A": kind("Keese_Soul"), "B": kind("Keese")})
        self.assertEqual(len(e), 1)
        self.assertIn("is not one of the 39 souls", e[0])

    def test_the_list_holds_39_souls(self):
        self.assertEqual(len(chk.SOULS), 39)

    def test_the_real_data_has_no_soul_error(self):
        self.assertEqual(chk.soul_errors(real()), [])

    def test_the_distinct_souls_over_kinds_not_exempt_are_the_39(self):
        k = real()
        got = {v["soul"] for v in k.values() if v.get("soul") and not v.get("soul_exempt")}
        self.assertEqual(got, set(chk.SOULS))
        self.assertEqual(len(got), 39)


if __name__ == "__main__":
    unittest.main()
