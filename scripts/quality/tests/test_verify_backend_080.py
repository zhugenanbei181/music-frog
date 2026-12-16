"""Negative and boundary checks for the non-UI runner."""

import hashlib
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[2] / "verify-backend-080.py"
SPEC = importlib.util.spec_from_file_location("verify_backend_080", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
VERIFY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFY)


class VerifyBackendTests(unittest.TestCase):
    def test_rejects_branch_name_wrong_head_and_dirty_inputs(self):
        pin = VERIFY.BASELINE
        with patch.object(VERIFY, "git") as git:
            with self.assertRaisesRegex(ValueError, "full SHA"):
                VERIFY.checked_tree("0.80")
            git.assert_not_called()
        with patch.object(VERIFY, "git", return_value="f" * 40):
            with self.assertRaisesRegex(ValueError, "checked-out"):
                VERIFY.checked_tree(pin)
        with patch.object(VERIFY, "git", side_effect=[pin, " M Cargo.lock"]):
            with self.assertRaisesRegex(ValueError, "clean checkout"):
                VERIFY.checked_tree(pin)

    def test_clean_checkout_still_needs_baseline_history(self):
        with patch.object(VERIFY, "git", side_effect=[VERIFY.BASELINE, ""]), patch.object(
            VERIFY.subprocess, "run", return_value=subprocess.CompletedProcess([], 1)
        ):
            with self.assertRaisesRegex(ValueError, "prove candidate ancestry"):
                VERIFY.checked_tree(VERIFY.BASELINE)

    def test_dedicated_home_drops_graphical_and_ambient_network_settings(self):
        inherited = {
            "HOME": "/not-a-real-home", "CARGO_HOME": "/known-dependency-cache",
            "DISPLAY": ":0", "WAYLAND_DISPLAY": "real", "ALL_PROXY": "not-a-test-proxy",
            "GITHUB_TOKEN": "not-a-fixture-secret", "SSH_AUTH_SOCK": "/not-a-fixture",
            "CONCORD_REAL_BINARY": "/unspecified-real-binary", "LD_PRELOAD": "/do-not-inherit.so",
        }
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, inherited, clear=True):
            target = Path(temp)
            env = VERIFY.isolated_environment(target)
            self.assertEqual(env["CARGO_HOME"], "/known-dependency-cache")
            for key in inherited.keys() - {"HOME", "CARGO_HOME"}:
                self.assertNotIn(key, env)
            for key in ("HOME", "MIHOMO_HOME", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR"):
                self.assertTrue(Path(env[key]).is_relative_to(target))
            self.assertEqual(env["CARGO_NET_OFFLINE"], "true")

    def test_native_run_blocks_non_loopback_interfaces(self):
        with patch.object(Path, "read_text", return_value="header\nheader\n lo: 0\n"):
            VERIFY.require_loopback_only()
        with patch.object(Path, "read_text", return_value="header\nheader\n lo: 0\n eth0: 0\n"):
            with self.assertRaisesRegex(ValueError, "only loopback"):
                VERIFY.require_loopback_only()

    def test_only_explicit_backend_packages_and_native_targets(self):
        all_packages = tuple(name for packages in VERIFY.SUITES.values() for name in packages)
        argv = VERIFY.test_command(all_packages, 1)
        self.assertNotIn("infiltrator-nsh", argv)
        self.assertNotIn("infiltrator-slint", argv)
        self.assertNotIn("--workspace", argv)
        self.assertIn("--locked", argv)
        self.assertIn("--offline", argv)
        self.assertIn("--no-tests", argv)
        self.assertEqual({entry[2] for entry in VERIFY.NATIVE}, {
            "native_loopback", "concord_owner", "concord_cli",
        })

    def test_failed_leg_keeps_exit_code_and_log_digest(self):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp)
            leg = VERIFY.run_leg(out, "local-fixture", [
                sys.executable, "-c", "print('observed refusal'); raise SystemExit(7)"
            ], dict(os.environ))
            log = (out / leg["log"]).read_bytes()
        self.assertEqual(leg["exit_code"], 7)
        self.assertIn(b"observed refusal", log)
        self.assertEqual(leg["sha256"], hashlib.sha256(log).hexdigest())
