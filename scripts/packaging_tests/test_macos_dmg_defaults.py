"""Exercise the macOS DMG launcher up to staging, without Apple tools."""

import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from product_identity import read_properties

SCRIPT = SCRIPTS.parent / "packaging/macos/create-dmg.sh"


class DmgDefaults(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.values = read_properties()
        self.no_staging = self.root / "absent-parent" / "tmp"
        for product in ("nsh", "slint"):
            app = self.values[f"desktop.{product}.macos_app_dir"]
            (self.root / "dist" / app / "Contents" / "MacOS").mkdir(parents=True)

    def launch(self, *args, **overrides):
        env = {**os.environ, "LC_ALL": "C", "TMPDIR": str(self.no_staging)}
        env.pop("APP_PRODUCT", None)
        env.pop("VOL_NAME", None)
        env.update(overrides)
        return subprocess.run(
            ["bash", "-x", str(SCRIPT), *args],
            cwd=self.root, env=env, text=True, capture_output=True, timeout=15,
        )

    def assert_preflight(self, result, *, app, output, volume):
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("mktemp:", result.stderr)
        self.assertNotIn("Staging DMG", result.stdout)
        self.assertFalse(self.no_staging.exists())
        chosen = {}
        for line in result.stderr.splitlines():
            if line.startswith(("+ APP_PATH=", "+ DMG_PATH=", "+ VOL_NAME=")):
                key, value = shlex.split(line[2:])[0].split("=", 1)
                chosen[key] = value
        self.assertEqual(chosen, {"APP_PATH": app, "DMG_PATH": output, "VOL_NAME": volume})
        self.assertEqual(list(self.root.rglob("*.dmg")), [])

    def test_defaults_follow_the_selected_registry_product(self):
        for product in (None, "nsh", "slint"):
            with self.subTest(product=product):
                key = f"desktop.{product or 'nsh'}"
                result = self.launch(**({"APP_PRODUCT": product} if product else {}))
                self.assert_preflight(
                    result,
                    app=f"dist/{self.values[f'{key}.macos_app_dir']}",
                    output=f"dist/{self.values[f'{key}.release_artifact_prefix']}-macOS.dmg",
                    volume=self.values[f"{key}.display_name"],
                )

    def test_explicit_paths_and_volume_win(self):
        app = "picked bundle/Review Build.app"
        output = "picked output/Review Build.dmg"
        (self.root / app).mkdir(parents=True)
        result = self.launch(output, app, APP_PRODUCT="slint", VOL_NAME="Review Volume")
        self.assert_preflight(result, app=app, output=output, volume="Review Volume")

    def test_unknown_product_fails_before_staging_even_with_overrides(self):
        app = self.values["desktop.nsh.macos_app_dir"]
        result = self.launch("picked.dmg", f"dist/{app}", APP_PRODUCT="retired", VOL_NAME="Picked")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("unknown product identity key: desktop.retired.", result.stderr)
        self.assertNotIn("mktemp", result.stderr)
