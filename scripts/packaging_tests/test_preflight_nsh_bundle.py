"""Negative controls for the local-only preview. Never build or launch NSH."""
import copy
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import preflight_nsh_bundle as check


class NshPreview(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.source = self.root / check.MANIFEST.parent / "src/main.rs"
        self.binary = self.root / check.NAME
        self.binary.write_bytes(b"fixture, not a real executable")
        self.binary.chmod(0o700)
        self.messages = [
            {"reason": "compiler-artifact", "package_id": "local", "features": [check.FEATURE],
             "target": {"kind": ["bin"], "name": check.NAME, "src_path": str(self.source)},
             "executable": str(self.binary)},
            {"reason": "build-finished", "success": True},
        ]

    def test_tree_rejects_identity_drift_and_bad_manifest(self):
        for item in ("Cargo.toml", "product-identity.properties", check.MANIFEST,
                     ".github/workflows/release.yml", ".github/workflows/release-neutral-crates.yml"):
            path = self.root / item
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(check.ROOT / item, path)
        self.source.parent.mkdir()
        self.source.touch()
        self.assertEqual(check.inspect_tree(self.root), check.inspect_tree(check.ROOT))
        registry = "product-identity.properties"
        for item, before, after in [
            (registry, "desktop.products=", "desktop.products=nsh,"),
            (registry, "android.products=", "android.products=nsh,"),
            (registry, "rust.non_product_binaries=", "rust.non_product_binaries=infiltrator-nsh,"),
            (registry, "desktop.nsh.binary_name=infiltrator-nsh", "desktop.nsh.binary_name=infiltrator-slint"),
            (check.MANIFEST, "publish = false", "publish = true"),
            (check.MANIFEST, "[[bin]]", '[[bin]]\nname="infiltrator-nsh"\n[[bin]]'),
            (check.MANIFEST, 'path = "src/main.rs"', 'path = "src/missing.rs"'),
            (".github/workflows/release.yml", "--bin infiltrator-nsh", "--bin infiltrator-slint"),
        ]:
            path = self.root / item
            original = path.read_text(encoding="utf-8")
            with self.subTest(item=item, before=before):
                path.write_text(original.replace(before, after), encoding="utf-8")
                with self.assertRaises(ValueError):
                    check.inspect_tree(self.root)
            path.write_text(original, encoding="utf-8")

    def select(self, messages):
        return check.select_binary(messages, "local", self.source, self.binary)

    def test_wrong_identity_or_failed_build(self):
        self.assertEqual(self.select(self.messages), self.binary)
        for change in ({"package_id": "other"}, {"features": []}, {"executable": "/tmp/other"}):
            messages = copy.deepcopy(self.messages)
            messages[0].update(change)
            with self.assertRaises(ValueError):
                self.select(messages)
        for messages in ([], self.messages[:1], self.messages[:1] + self.messages):
            with self.assertRaises(ValueError):
                self.select(messages)
        self.messages[0]["target"]["kind"] = ["lib"]
        with self.assertRaises(ValueError):
            self.select(self.messages)

    def test_empty_or_linked_binary(self):
        self.binary.write_bytes(b"")
        with self.assertRaises(ValueError):
            self.select(self.messages)
        self.binary.unlink()
        try:
            self.binary.symlink_to(Path(__file__))
        except OSError:
            self.skipTest("symlinks unavailable")
        with self.assertRaises(ValueError):
            self.select(self.messages)

    def test_copy_only_and_check_digest(self):
        with patch.object(check.subprocess, "check_output", side_effect=AssertionError):
            target = self.root / "preview"
            self.assertEqual(check.stage(self.binary, target), check.digest(self.binary))
            self.assertEqual(list((target / "bin").iterdir()), [target / "bin" / check.NAME])
            with patch.object(check, "digest", side_effect=["original", "changed"]):
                with self.assertRaisesRegex(ValueError, "digest mismatch"):
                    check.stage(self.binary, self.root / "bad")


if __name__ == "__main__":
    unittest.main()
