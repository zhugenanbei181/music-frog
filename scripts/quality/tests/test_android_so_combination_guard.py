"""Tests for the Android .so packaging and symbol combination guard."""

import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

QUALITY = Path(__file__).resolve().parents[1]
REPO = QUALITY.parents[1]
sys.path.insert(0, str(REPO / "scripts"))
sys.path.insert(0, str(QUALITY))

SPEC = importlib.util.spec_from_file_location(
    "android_so_combination_guard",
    QUALITY / "android-so-combination-guard.py",
)
assert SPEC is not None and SPEC.loader is not None
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


class AndroidSoCombinationGuardTests(unittest.TestCase):
    def test_repo_gradle_and_identity_pass_guard(self) -> None:
        gradle_text = (REPO / "android/app/build.gradle.kts").read_text(encoding="utf-8")
        self.assertEqual(GUARD.gradle_problems(gradle_text), [])

        props_text = (REPO / "product-identity.properties").read_text(encoding="utf-8")
        self.assertEqual(GUARD.product_identity_problems(props_text), [])

    def test_swapping_jni_builds_is_rejected(self):
        gradle = (REPO / GUARD.BUILD_GRADLE).read_text()
        for source, swapped in (
            ("dependsOn(buildNshAndroidRust)", "dependsOn(buildSlintAndroidRust)"),
            ('.absolutePath, "slint"', '.absolutePath, "nsh"'),
            ('"generated/lockedJniLibs"', '"src/main/jniLibs"'),
        ):
            self.assertTrue(GUARD.gradle_problems(gradle.replace(source, swapped)))

    def test_only_one_shared_bridge_and_a_locked_engine_are_packaged(self):
        libraries = {GUARD.HOST, "libmihomo.so"}
        for flavor in ("nsh", "slint"):
            self.assertEqual(GUARD.so_boundary_problems(flavor, libraries), [])
            self.assertTrue(GUARD.so_boundary_problems(flavor, {GUARD.HOST}))
            self.assertTrue(GUARD.so_boundary_problems(flavor, libraries | {"libnsh.so"}))
        self.assertTrue(GUARD.so_boundary_problems("retired", libraries))
        self.assertTrue(GUARD.product_identity_problems("android.products=nsh,slint,extra"))

    def test_entry_points_are_required_and_mutually_exclusive(self):
        for flavor, required in GUARD.REQUIRED_SYMBOLS.items():
            self.assertEqual(GUARD.native_symbol_boundary_problems(flavor, required), [])
            for symbol in required:
                self.assertTrue(GUARD.native_symbol_boundary_problems(flavor, required - {symbol}))
            self.assertTrue(GUARD.native_symbol_boundary_problems(flavor, set.union(*GUARD.REQUIRED_SYMBOLS.values())))

    def test_real_host_check_must_use_defined_dynamic_symbols(self):
        with tempfile.TemporaryDirectory() as base:
            host = Path(base) / "x86_64" / GUARD.HOST
            host.parent.mkdir()
            host.touch()
            with patch.object(GUARD.subprocess, "run") as run:
                run.return_value.stdout = GUARD.SLINT_ENTRY + "\n"
                self.assertEqual(GUARD.linked_host_problems("slint", host, Path("llvm-nm")), [])
                self.assertTrue(GUARD.linked_host_problems("nsh", host, Path("llvm-nm")))
                self.assertIn("--defined-only", run.call_args.args[0])
                self.assertIn("--dynamic", run.call_args.args[0])


if __name__ == "__main__":
    unittest.main()
