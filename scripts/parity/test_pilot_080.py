"""Regression tests for the non-publishing 0.80 pilot runner."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import pilot_080 as pilot


class PilotTests(unittest.TestCase):
    PIN = pilot.BASELINE

    def test_ref_and_abbreviated_sha_are_rejected_before_shelling_out(self):
        with patch.object(pilot, "git") as git:
            for sha in ("0.80", "HEAD", self.PIN[:7], "v0.80.0"):
                with self.assertRaisesRegex(ValueError, "full, lower-case"):
                    pilot.checked_tree(sha)
            git.assert_not_called()

    def test_mismatched_head_and_dirty_tree_are_distinct_failures(self):
        with patch.object(pilot, "git", return_value="f" * 40):
            with self.assertRaisesRegex(ValueError, "HEAD does not match"):
                pilot.checked_tree(self.PIN)
        with patch.object(pilot, "git", side_effect=[self.PIN, " M Cargo.lock"]):
            with self.assertRaisesRegex(ValueError, "not clean"):
                pilot.checked_tree(self.PIN)

    def test_clean_checkout_still_needs_history_proof(self):
        with patch.object(pilot, "git", side_effect=[self.PIN, ""]), patch.object(
            pilot.subprocess, "run", return_value=subprocess.CompletedProcess([], 1)
        ):
            with self.assertRaisesRegex(ValueError, "not proven to descend"):
                pilot.checked_tree(self.PIN)
        with patch.object(pilot, "git", side_effect=[self.PIN, "", "a" * 40]), patch.object(
            pilot.subprocess, "run", return_value=subprocess.CompletedProcess([], 0)
        ) as ancestry:
            self.assertEqual(pilot.checked_tree(self.PIN), "a" * 40)
            self.assertEqual(ancestry.call_args.args[0], [
                "git", "merge-base", "--is-ancestor", pilot.BASELINE, self.PIN
            ])

    def test_uses_twenty_registry_declarations_and_only_a_subset(self):
        rows = pilot.registry_rows()
        keys = {(row["feature_id"], row["surface"]) for row in rows}
        self.assertEqual(len(keys), 20)
        self.assertEqual({r["surface"] for r in rows}, {"nsh", "slint"})
        self.assertEqual(pilot.commands("inspect"), [])

    def test_missing_or_failed_certificate_is_never_a_pass(self):
        with tempfile.TemporaryDirectory() as output:
            out = Path(output)
            self.assertFalse(pilot.certificate_covers_pilot(out))
            report = out / "certification/certification.json"
            report.parent.mkdir()
            cells = [
                {"feature_id": feature, "surface": surface, "viewport": viewport, "status": "certified"}
                for feature in pilot.FEATURES for surface in pilot.SURFACES
                for viewport in ("standard", "compact")
            ]
            for invalid in (cells[:-1], [*cells[:-1], cells[0]], [*cells, cells[0]]):
                report.write_text(json.dumps({"cells": invalid}))
                self.assertFalse(pilot.certificate_covers_pilot(out))
            report.write_text(json.dumps({"cells": cells}))
            self.assertTrue(pilot.certificate_covers_pilot(out))
            cells[-1]["status"] = "uncertified"
            report.write_text(json.dumps({"cells": cells}))
            self.assertFalse(pilot.certificate_covers_pilot(out))

    def test_failed_process_is_recorded_with_the_original_log_digest(self):
        with tempfile.TemporaryDirectory() as output:
            out = Path(output)
            step = pilot.run_step(out, "case", [sys.executable, "-c", "print('observed'); raise SystemExit(7)"])
            log = (out / step["log"]).read_bytes()
            self.assertEqual(step["exit_code"], 7)
            self.assertIn(b"observed", log)
            self.assertEqual(step["log_sha256"], hashlib.sha256(log).hexdigest())


if __name__ == "__main__":
    unittest.main()
