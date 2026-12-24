#!/usr/bin/env python3
"""Positive and negative contract tests for the NSH key-freshness guard.

The guard's own `--self-test` proves each rule on one planted row. This file
proves the same rules from the outside: it loads the guard by path and plants
mutations into the live NSH sources, so a guard that only bit inside its own
process would still be caught here.

The published fact under test: a row kept by a keyed list must deliver a
changing fact reactively, or carry it in the key - reading the item once and
rendering from that snapshot freezes every later change.
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import unittest


QUALITY = pathlib.Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "nsh_key_freshness_guard",
    QUALITY / "nsh-key-freshness-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


class NshKeyFreshnessGuardPlantTests(unittest.TestCase):
    def test_the_real_tree_is_clean(self) -> None:
        self.assertEqual(GUARD.violations(), [])

    def test_an_identity_key_over_a_one_shot_snapshot_is_caught(self) -> None:
        """The Runtime defect's shape: key names the row, content is a snapshot."""
        target = GUARD.PAGES / "logs.rs"
        text = target.read_text(encoding="utf-8")
        planted = text.replace(
            'format!("log:{:?}:{}:{}", self.id, self.label, self.detail)',
            'format!("log:{:?}", self.id)',
            1,
        )
        self.assertNotEqual(planted, text)
        found = GUARD.violations_with(planted, target)
        self.assertTrue(
            any("reads `label`" in item for item in found)
            and any("reads `detail`" in item for item in found),
            found,
        )

    def test_a_match_snapshot_outside_dynamic_is_caught(self) -> None:
        """The Runtime defect itself: the dynamic wrapper is what delivers."""
        target = GUARD.PAGES / "runtime.rs"
        text = target.read_text(encoding="utf-8")
        planted = text.replace(
            "dynamic(move || match row.get() {",
            "match row.get_untracked() {",
            1,
        )
        self.assertNotEqual(planted, text)
        found = GUARD.violations_with(planted, target)
        # The key carries the section title and the fact labels; the observed
        # values (`facts`) are what it does not carry, so they are what freezes.
        self.assertTrue(any("reads `facts`" in item for item in found), found)

    def test_the_runtime_row_stays_reactive(self) -> None:
        self.assertEqual(
            [item for item in GUARD.all_findings() if "runtime.rs" in item[0]], []
        )

    def test_the_doctor_fact_key_is_not_flagged(self) -> None:
        """Facts in the key are accepted when the content is built in dynamic."""
        self.assertEqual(
            [item for item in GUARD.all_findings() if "doctor.rs" in item[0]], []
        )

    def test_the_profile_identity_key_is_not_flagged(self) -> None:
        """An identity-only key is accepted when the row reads reactively."""
        self.assertEqual(
            [item for item in GUARD.all_findings() if "profiles.rs" in item[0]], []
        )

    def test_the_inventory_covers_every_live_finding(self) -> None:
        """Nothing hides outside the ratchet, and every entry is live."""
        live = GUARD.all_findings()
        self.assertEqual(GUARD.covered(live, GUARD.ACCEPTED_FROZEN_ROWS), [])
        self.assertEqual(
            sum(count for count, _reason in GUARD.ACCEPTED_FROZEN_ROWS.values()),
            len(live),
        )

    def test_a_new_frozen_row_is_not_covered(self) -> None:
        fresh = [("crates/infiltrator-nsh/src/pages/brand_new.rs", "detail", "message")]
        self.assertEqual(GUARD.covered(fresh, GUARD.ACCEPTED_FROZEN_ROWS), fresh)

    def test_a_repaid_entry_is_reported(self) -> None:
        notices = GUARD.stale_inventory(
            accepted={("crates/infiltrator-nsh/src/pages/gone.rs", "field"): (1, "repaid")}
        )
        self.assertTrue(any("ACCEPTED_FROZEN_ROWS" in notice for notice in notices), notices)


if __name__ == "__main__":
    unittest.main()
