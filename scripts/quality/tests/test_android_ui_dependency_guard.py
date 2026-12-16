"""Guard flavor isolation and the NSH Java source staging boundary."""

from __future__ import annotations

import hashlib
import importlib.util
import io
import os
from pathlib import Path
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]


def load_module(name: str, path: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


guard = load_module("android_ui_dependency_guard", "scripts/quality/android-ui-dependency-guard.py")
runtime = load_module("prepare_nsh_runtime", "android/prepare_nsh_runtime.py")


class AndroidUiDependencyGuardTests(unittest.TestCase):
    def setUp(self):
        self.host = tomllib.loads((ROOT / "crates/infiltrator-android/Cargo.toml").read_text())

    def test_products_have_independent_entrypoints(self):
        self.assertEqual(guard.manifest_problems(ROOT), [])
        self.assertEqual(guard.entry_problems(ROOT), [])

    def test_android_must_not_enable_desktop_backends(self):
        for ui in ("infiltrator-nsh", "infiltrator-slint"):
            with self.subTest(ui=ui):
                dep = self.host["target"][guard.ANDROID]["dependencies"][ui]
                dep.pop("default-features")
                self.assertTrue(any(ui in issue for issue in guard.features_problems(self.host)))

    def test_cross_flavor_or_default_runtime_is_rejected(self):
        self.host["features"]["default"] = ["slint-ui"]
        self.host["features"]["nsh-ui"].append("dep:slint")
        self.assertEqual(len(guard.features_problems(self.host)), 2)


class NshRuntimeStagingTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.base = Path(directory.name)
        self.lock = self.base / "Cargo.lock"
        self.output = self.base / "out"
        self.cache = self.base / "registry/cache/test/nsh-platform-android-0.9.0.crate"
        self.cache.parent.mkdir(parents=True)
        env = patch.dict(os.environ, CARGO_HOME=str(self.base))
        env.start()
        self.addCleanup(env.stop)

    def make_crate(self, loader: bytes = b'System.loadLibrary("nsh");'):
        with tarfile.open(self.cache, "w:gz") as archive:
            for name, data in (("Native.java", loader), ("NshView.java", b"view"), ("../Escape.java", b"x")):
                info = tarfile.TarInfo(f"nsh-platform-android-0.9.0/java/{runtime.JAVA}/{name}")
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))
        sha = hashlib.sha256(self.cache.read_bytes()).hexdigest()
        self.lock.write_text(f'[[package]]\nname="nsh-platform-android"\nversion="0.9.0"\nchecksum="{sha}"\n')

    def test_java_bootstrap_links_shared_host_and_cannot_escape(self):
        self.make_crate()
        runtime.stage(self.lock, self.output, offline=True)
        target = self.output / runtime.JAVA
        self.assertNotIn("System.loadLibrary", (target / "Native.java").read_text())
        self.assertEqual((target / "NshView.java").read_text(), "view")
        self.assertFalse((target.parent / "Escape.java").exists())

    def test_corrupt_cache_fails_closed_before_extraction(self):
        self.make_crate()
        self.cache.write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "does not match Cargo.lock"):
            runtime.stage(self.lock, self.output, offline=True)
        self.assertFalse(self.output.exists())

    def test_changed_jni_loader_fails_closed(self):
        self.make_crate(b"unexpected")
        with self.assertRaisesRegex(ValueError, "bootstrap changed"):
            runtime.stage(self.lock, self.output, offline=True)

    def test_offline_build_never_fetches_a_missing_archive(self):
        self.make_crate()
        self.cache.unlink()
        with patch.object(runtime.urllib.request, "urlopen") as urlopen:
            with self.assertRaises(FileNotFoundError):
                runtime.stage(self.lock, self.output, offline=True)
            urlopen.assert_not_called()


if __name__ == "__main__":
    unittest.main()
