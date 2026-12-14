#!/usr/bin/env python3
"""Plant Windows installer identity drift in disposable release fixtures."""

from pathlib import Path
import re
import shutil
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[3]
NSIS = Path("packaging/windows/nsis")
WORKFLOW = Path(".github/workflows/release.yml")
REGISTRY = Path("product-identity.properties")
sys.path.insert(0, str(ROOT / "scripts"))
from generate_windows_installers import generate, problems
from product_identity import read_properties


class InstallerIdentityTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for path in (REGISTRY, WORKFLOW, Path("Cargo.toml"), Path("scripts/product_identity.py")):
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, self.root / path)
        shutil.copytree(ROOT / NSIS, self.root / NSIS)
        self.registry = self.root / REGISTRY
        self.values = read_properties(self.registry)
        self.installers = {
            product: self.root / self.values[f"desktop.{product}.windows_nsis_script"]
            for product in ("iced", "bevy", "slint")
        }
        self.assertEqual(problems(self.root), [])

    def test_independent_identity_mutations(self):
        directives = (
            'Name "',
            'InstallDir "',
            'InstallDirRegKey HKLM "',
            '!define ARP_KEY "',
            'WriteRegStr HKLM "${ARP_KEY}" "DisplayName" "',
            'WriteRegStr HKLM "${ARP_KEY}" "Publisher" "',
            'WriteRegStr HKLM "${ARP_KEY}" "DisplayIcon" "',
            'CreateShortcut "$DESKTOP\\',
            'DeleteRegKey HKLM "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\',
            'DeleteRegKey HKLM "Software\\MusicFrog\\',
            'DeleteRegKey HKCR "',
        )
        for product, script in self.installers.items():
            source = script.read_text(encoding="utf-8")
            for directive in directives:
                with self.subTest(product=product, directive=directive):
                    pattern = r"(?m)^[ \t]*" + re.escape(directive)
                    changed, count = re.subn(pattern, lambda m: m[0] + "Wrong-", source)
                    self.assertEqual(count, 1, "mutation must hit one real directive")
                    script.write_text(changed, encoding="utf-8")
                    try:
                        self.assertTrue(problems(self.root), "undetected NSIS drift")
                    finally:
                        script.write_text(source, encoding="utf-8")

    def test_wrong_build_output_even_with_correct_smoke_check(self):
        workflow = self.root / WORKFLOW
        source = workflow.read_text(encoding="utf-8")
        # Leave test -s intact: a substring check could still find the right name.
        prefix = self.values["desktop.bevy.windows_installer_prefix"]
        argument = f'"$BIN_PATH" "dist/{prefix}-x86_64.exe"'
        self.assertEqual(source.count(argument), 1)
        changed = source.replace(argument, '"$BIN_PATH" "dist/Wrong-Setup-x86_64.exe"')
        workflow.write_text(changed, encoding="utf-8")
        self.assertTrue(problems(self.root), "undetected workflow prefix mismatch")

    def test_registry_change_regenerates_all_installers_idempotently(self):
        key = "desktop.iced.windows_publisher"
        source = self.registry.read_text(encoding="utf-8")
        original = f"{key}={self.values[key]}"
        self.assertEqual(source.count(original), 1)
        changed = source.replace(original, f"{key}=Fixture Studio")
        self.registry.write_text(changed, encoding="utf-8")
        self.assertTrue(problems(self.root), "stale generated installer accepted")
        for script in self.installers.values():
            script.unlink()
        generate(self.root)
        self.assertEqual(problems(self.root), [])
        iced = self.installers["iced"].read_text(encoding="utf-8")
        self.assertIn('"Publisher" "Fixture Studio"', iced)
        first = {path: path.read_bytes() for path in self.installers.values()}
        generate(self.root)
        self.assertEqual({path: path.read_bytes() for path in first}, first)


if __name__ == "__main__":
    unittest.main()
