"""Exercise the independent local checker with the packaging quality fixture."""

import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parents[1]
CHECKER = SCRIPTS / "verify-release-catalog-fixture.py"
GENERATOR = SCRIPTS / "generate-release-manifest.py"
SPEC = importlib.util.spec_from_file_location("verify_release_catalog_fixture", CHECKER)
VERIFY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFY)

# Same two-product filenames and marker bytes as verify-packaging.py.
# Declare the intended identity here, not by calling the producer's inference.
FORMATS = (
    ("Setup-x86_64.exe", "windows_nsis", "x86_64-pc-windows-msvc"),
    ("Windows-x86_64.zip", "archive", "x86_64-pc-windows-msvc"),
    ("macOS-arm64.dmg", "macos_dmg", "aarch64-apple-darwin"),
    ("macOS-arm64.tar.gz", "archive", "aarch64-apple-darwin"),
    ("Linux-x86_64.AppImage", "linux_appimage", "x86_64-unknown-linux-gnu"),
    ("Linux-aarch64.AppImage", "linux_appimage", "aarch64-unknown-linux-gnu"),
    ("Linux-x86_64.tar.gz", "archive", "x86_64-unknown-linux-gnu"),
    ("Android-arm64-v8a-release.apk", "android_apk", "aarch64-linux-android"),
)


def write_json(path, value):
    path.write_text(json.dumps(value), encoding="utf-8")


def generate_fixture(root):
    dist = root / "dist"
    dist.mkdir(parents=True)
    expected = []
    for product, display in (("nsh", "NSH"), ("slint", "Slint")):
        packages = [(f"Infiltrator-{display}-{suffix}", kind, target)
                    for suffix, kind, target in FORMATS]
        packages.append((f"infiltrator-{product}_0.81.0_amd64.deb",
                         "linux_deb", "x86_64-unknown-linux-gnu"))
        for name, kind, target in packages:
            (dist / name).write_bytes(f"binary content for {name}\n".encode())
            expected.append(dict(name=name, product=product, target_triple=target, pkg_type=kind))
    version, repository = "0.81.0", "fixture-owner/catalog"
    write_json(root / "expected.json", {
        "fixture": "music-frog-release-catalog-v1", "version": version,
        "repository": repository, "artifacts": expected,
    })
    subprocess.run([
        sys.executable, "-B", str(GENERATOR),
        "--version", version, "--repository", repository, "--dist-dir", "dist",
    ], cwd=root, check=True, capture_output=True, timeout=15)


class ReleaseCatalogFixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.generated = Path(directory.name) / "pristine"
        generate_fixture(cls.generated)

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = shutil.copytree(self.generated, Path(directory.name) / "fixture")

    def read(self, name):
        return json.loads((self.root / name).read_bytes())

    def cli(self):
        result = subprocess.run(
            [sys.executable, "-B", str(CHECKER), "--fixture-root", str(self.root)],
            cwd=self.root.parent, check=False, capture_output=True, text=True, timeout=15,
        )
        return result.returncode, result.stdout, result.stderr

    def test_import_does_not_run_the_cli_or_modify_inputs(self):
        command = ("import runpy; import sys; "
                   "assert callable(runpy.run_path(sys.argv[1])['verify'])")
        before = self.snapshot()
        result = subprocess.run(
            [sys.executable, "-B", "-c", command, str(CHECKER),
             "--fixture-root", str(self.root)],
            cwd=self.root.parent, check=False, capture_output=True, text=True, timeout=15,
        )
        self.assertEqual((result.returncode, result.stdout, result.stderr), (0, "", ""))
        self.assertEqual(self.snapshot(), before)

    def snapshot(self):
        return {path.relative_to(self.root): path.read_bytes()
                for path in self.root.rglob("*") if path.is_file()}

    def test_valid_catalog_is_deterministic_and_accepts_shared_targets(self):
        rows = self.read("latest.json")["packages"]
        shared = [row for row in rows if row["target_triple"] == "x86_64-unknown-linux-gnu"]
        self.assertEqual({row["product"] for row in shared}, {"nsh", "slint"})
        self.assertEqual({row["pkg_type"] for row in shared}, {"linux_appimage", "linux_deb", "archive"})
        self.assertEqual(VERIFY.verify(self.root), 18)
        before = self.snapshot()
        expected = (0, "release catalog fixture: OK (18 packages, legacy artifacts empty)\n", "")
        self.assertEqual(self.cli(), expected)
        self.assertEqual(self.cli(), expected)
        self.assertEqual(self.snapshot(), before)
        for filename, key in (("release-manifest.json", "artifacts"), ("latest.json", "packages")):
            catalog = self.read(filename)
            catalog[key].reverse()
            write_json(self.root / filename, catalog)
        self.assertEqual(self.cli(), expected)

    def test_legacy_map_must_be_present_and_exactly_an_empty_object(self):
        original = self.read("latest.json")
        for present, value in ((False, None), (True, None), (True, []), (True, {}),
                               (True, {"x86_64-unknown-linux-gnu": {"url": "https://example.invalid"}})):
            catalog = dict(original)
            if present:
                catalog["artifacts"] = value
            else:
                del catalog["artifacts"]
            write_json(self.root / "latest.json", catalog)
            with self.subTest(present=present, value=value):
                if present and value == {}:
                    self.assertEqual(VERIFY.verify(self.root), 18)
                else:
                    with self.assertRaisesRegex(VERIFY.FixtureError, r"latest\.artifacts"):
                        VERIFY.verify(self.root)

    def test_swapping_peers_in_both_catalogs_is_rejected(self):
        for filename, key in (("release-manifest.json", "artifacts"), ("latest.json", "packages")):
            catalog = self.read(filename)
            for row in catalog[key]:
                row["product"] = {"nsh": "slint", "slint": "nsh"}[row["product"]]
            write_json(self.root / filename, catalog)
        with self.assertRaisesRegex(VERIFY.FixtureError, "product differs"):
            VERIFY.verify(self.root)

    def test_duplicate_cannot_hide_missing_name_at_same_count(self):
        for filename, key in (("release-manifest.json", "artifacts"), ("latest.json", "packages")):
            path = self.root / filename
            pristine = path.read_bytes()
            with self.subTest(filename=filename):
                catalog = self.read(filename)
                catalog[key][1] = dict(catalog[key][0])
                write_json(path, catalog)
                with self.assertRaisesRegex(VERIFY.FixtureError, "duplicate filename"):
                    VERIFY.verify(self.root)
            path.write_bytes(pristine)

    def test_missing_or_unexpected_name_is_not_a_match(self):
        path = self.root / "latest.json"
        baseline = path.read_bytes()
        for replace in (False, True):
            with self.subTest(replace=replace):
                catalog = json.loads(baseline)
                if replace:
                    catalog["packages"][0]["name"] = "unexpected.exe"
                else:
                    catalog["packages"].pop(0)
                write_json(path, catalog)
                with self.assertRaisesRegex(VERIFY.FixtureError, "missing=.+; unexpected="):
                    VERIFY.verify(self.root)

    def test_both_catalogs_compare_target_format_url_digest_and_size(self):
        for filename, key, url, size in (
            ("release-manifest.json", "artifacts", "download_url", "size_bytes"),
            ("latest.json", "packages", "url", "size"),
        ):
            path = self.root / filename
            pristine = path.read_bytes()
            for field, replacement in (
                ("target_triple", "wrong-target"), ("pkg_type", "wrong-format"),
                (url, "https://example.invalid/not-the-fixture"),
                ("sha256", "0" * 64), (size, 17), (size, float(self.read(filename)[key][0][size])),
            ):
                with self.subTest(filename=filename, field=field, value=replacement):
                    catalog = json.loads(pristine)
                    catalog[key][0][field] = replacement
                    write_json(path, catalog)
                    with self.assertRaisesRegex(VERIFY.FixtureError, f"{field} differs"):
                        VERIFY.verify(self.root)
                path.write_bytes(pristine)

    def test_bad_cli_input_has_a_repeatable_nonzero_result(self):
        catalog = self.read("latest.json")
        catalog["packages"][0]["sha256"] = "f" * 64
        write_json(self.root / "latest.json", catalog)
        before = self.snapshot()
        result = self.cli()
        self.assertEqual(result[0:2], (1, ""))
        self.assertIn("sha256 differs", result[2])
        self.assertEqual(self.cli(), result)
        self.assertEqual(self.snapshot(), before)

    def test_real_or_missing_payload_cannot_pass_the_fixture_check(self):
        path = next((self.root / "dist").iterdir())
        path.write_bytes(b"\x7fELF" + b"\0" * (path.stat().st_size - 4))
        with self.assertRaisesRegex(VERIFY.FixtureError, "synthetic fixture bytes"):
            VERIFY.verify(self.root)
        path.unlink()
        with self.assertRaisesRegex(VERIFY.FixtureError, "dist: missing="):
            VERIFY.verify(self.root)

    def test_catalog_cannot_escape_fixture_directory_by_symlink_or_filename(self):
        path = self.root / "latest.json"
        outside = path.rename(self.root.parent / "synthetic-latest.json")
        try:
            path.symlink_to(outside)
        except (NotImplementedError, OSError) as error:
            self.skipTest(f"no symlinks available: {error}")
        with self.assertRaisesRegex(VERIFY.FixtureError, "not a symlink"):
            VERIFY.verify(self.root)
        path.unlink()
        outside.rename(path)
        spec = self.read("expected.json")
        spec["artifacts"][0]["name"] = "../synthetic-latest.json"
        write_json(self.root / "expected.json", spec)
        with self.assertRaisesRegex(VERIFY.FixtureError, "plain filename"):
            VERIFY.verify(self.root)

    def test_duplicate_json_keys_are_rejected_rather_than_overwritten(self):
        path = self.root / "latest.json"
        text = path.read_text(encoding="utf-8")
        path.write_text('{"artifacts":{"stale":1},' + text[1:], encoding="utf-8")
        with self.assertRaisesRegex(VERIFY.FixtureError, "duplicate JSON key 'artifacts'"):
            VERIFY.verify(self.root)
