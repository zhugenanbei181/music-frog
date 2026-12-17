"""The foreign verification plan must not turn skipped checks into results."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[3]


class ForeignTargetEvidence(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name)
        self.evidence = self.repo / "receipts"
        for name in ("Cargo.toml", "product-identity.properties", "scripts/product_identity.py",
                     "scripts/blocked/foreign-target-evidence.sh", "scripts/blocked/lib.sh"):
            dest = self.repo / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, dest)
        for name in ("scripts/blocked/check-blocked-coverage.py", "scripts/quality/apple-ci-deferral-guard.py",
                     "scripts/quality/verify-packaging.py", "scripts/quality/release-build-target-guard.py",
                     "scripts/quality/android-product-identity-guard.py"):
            self.guard(name, 0)
        for name in ("cross-check", "android-check"):
            (self.repo / "scripts" / (name + ".sh")).write_text("echo ran >> \"$HOME/" + name + ".calls\"\nexit 0\n")

    def guard(self, name, code):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("raise SystemExit(" + str(code) + ")\n")

    def run_plan(self, *args):
        env = {"HOME": str(self.repo), "PATH": os.path.dirname(sys.executable) + ":" + os.defpath,
               "LC_ALL": "C", "PYTHONDONTWRITEBYTECODE": "1", "BLOCKED_EVIDENCE_ROOT": str(self.evidence)}
        cmd = ["bash", "scripts/blocked/foreign-target-evidence.sh", "--dry-run", "--strict", *args]
        result = subprocess.run(cmd, cwd=self.repo, env=env, capture_output=True, text=True, timeout=45)
        report = self.evidence / "foreign-target-evidence/foreign-legs.md"
        self.assertTrue(report.is_file(), result.stderr)
        return result, report.read_text()

    def test_skips_reported_and_neither_probe_called(self):
        status, report = self.run_plan("--skip-cross-check", "--skip-android-check")
        self.assertEqual(status.returncode, 0, status.stderr)
        for name in ("cross-check", "android-check"):
            self.assertFalse((self.repo / (name + ".calls")).exists())
            self.assertIn("**SKIP**: scripts/" + name + ".sh", report)
        self.assertNotIn("aarch64 Linux and Windows product crates compile", report)

    def test_failed_host_check_is_not_green_in_the_artifact(self):
        self.guard("scripts/quality/verify-packaging.py", 1)
        status, report = self.run_plan("--skip-android-check")
        self.assertEqual(status.returncode, 1, status.stderr)
        self.assertIn("**FAIL**: verify-packaging.py", report)
        self.assertIn("**OK**: cross-check.sh", report)
        self.assertIn("**SKIP**: scripts/android-check.sh", report)
        self.assertTrue((self.repo / "cross-check.calls").is_file())
        self.assertFalse((self.repo / "android-check.calls").exists())

    def test_only_current_products_and_no_false_device_or_bundle_results(self):
        result, report = self.run_plan("--skip-cross-check", "--skip-android-check")
        self.assertEqual(result.returncode, 0, result.stderr)
        version = tomllib.loads((self.repo / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        for surface, name, app in (("nsh", "NSH", "Shell"), ("slint", "Slint", "Lumen")):
            self.assertIn("build-nsis.sh " + surface + " " + version, report)
            self.assertIn("Infiltrator-" + name + "-Setup-x86_64.exe", report)
            self.assertIn("dist/" + app + ".app", report)
            self.assertIn(":app:assemble" + surface.title() + "Release", report)
        for retired in ("infiltrator-iced", "infiltrator-bevy", "Ice.app", ":app:assembleCompose", ":app:assembleBevy"):
            self.assertNotIn(retired, report)
        self.assertIn("not an iOS app", report)
        self.assertIn("not run by this script", report)


if __name__ == "__main__":
    unittest.main()
