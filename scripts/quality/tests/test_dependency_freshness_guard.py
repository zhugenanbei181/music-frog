"""Regression checks for the all-source dependency freshness guard."""

import importlib.util
import json
import subprocess
import sys
import unittest
from pathlib import Path

QUALITY = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "dependency_freshness_guard",
    QUALITY / "dependency-freshness-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


class DependencyFreshnessGuardTests(unittest.TestCase):
    def test_repository_tree_is_clean(self):
        self.assertEqual(GUARD.check_tree(GUARD.REPO_ROOT), [])

    def test_ledger_has_exactly_the_known_sources_and_reviewed_entries(self):
        ledger = json.loads(
            (GUARD.REPO_ROOT / GUARD.LEDGER).read_text(encoding="utf-8")
        )
        self.assertEqual(set(ledger["sources"]), set(GUARD.SOURCE_NAMES))
        self.assertTrue(ledger["sources"]["root_cargo"]["entries"])
        self.assertTrue(ledger["sources"]["lumen_tools"]["entries"])
        self.assertTrue(ledger["allowlist"])

    def test_declared_drift_in_a_scratch_tree_is_rejected(self):
        with GUARD._fixture() as fixture:
            fixture.write_manifest('demo = "1.2.3"\n')
            problems = fixture.check()
        self.assertTrue(
            any("declared `1.2.3` drifted" in item for item in problems)
        )

    def test_enforce_report_is_machine_readable_and_clean(self):
        result = subprocess.run(
            [
                sys.executable,
                str(QUALITY / "dependency-freshness-guard.py"),
                "--mode",
                "enforce",
                "--report",
                "-",
            ],
            check=False,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        payload = json.loads(result.stdout)
        self.assertTrue(payload["offline"])
        self.assertEqual(payload["status"], "clean")
        self.assertEqual(payload["findings"], [])


if __name__ == "__main__":
    unittest.main()
