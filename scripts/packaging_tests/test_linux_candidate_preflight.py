"""Exercise the public ELF preflight with real linker metadata, never execution."""

import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
LINUX = ROOT / "packaging/linux"
VERIFIER = LINUX / "verify-linux-artifacts.py"
HOST_ARCH = platform.machine()
SUPPORTED_ARCHES = ("x86_64", "aarch64")


def make_candidate(root: Path, needed: str) -> Path:
    """Link against a synthetic versioned DSO, not the build host's libc.

    This is a tiny isolated ELF fixture; it is never run or packaged. It
    expresses an exact version need independently of the runner's glibc.
    """
    root.mkdir()
    library = root / "fixture.c"
    library.write_text("int fixture_symbol(void) { return 0; }\n")
    versions = root / "fixture.map"
    versions.write_text(f"GLIBC_{needed} {{ global: fixture_symbol; local: *; }};\n")
    dso = root / "libabi-fixture.so"
    subprocess.run(
        ["cc", "-nostdlib", "-fPIC", "-shared", f"-Wl,--version-script={versions}",
         "-Wl,-soname,libabi-fixture.so", "-o", str(dso), str(library)],
        check=True,
        capture_output=True,
    )
    source = root / "main.c"
    source.write_text(
        "extern int fixture_symbol(void);\n"
        "volatile int fixture_value;\n"
        "void _start(void) { fixture_value = fixture_symbol(); __builtin_trap(); }\n"
    )
    binary = root / "candidate"
    subprocess.run(
        ["cc", "-nostdlib", "-fno-stack-protector", "-Wl,-e,_start",
         "-o", str(binary), str(source), str(dso)],
        check=True,
        capture_output=True,
    )
    return binary


def preflight(path: Path, arch: str = HOST_ARCH) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, "-B", str(VERIFIER), "--arch", arch, "--binary", str(path)],
        capture_output=True,
        text=True,
        check=False,
        timeout=15,
    )


@unittest.skipUnless(
    sys.platform == "linux"
    and HOST_ARCH in SUPPORTED_ARCHES
    and shutil.which("cc")
    and shutil.which("readelf"),
    "requires a Linux C compiler and readelf on a supported architecture",
)
class LinuxCandidatePreflight(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        scratch = tempfile.TemporaryDirectory()
        cls.addClassCleanup(scratch.cleanup)
        cls.root = Path(scratch.name)
        cls.at_floor = make_candidate(cls.root / "legacy", "2.17")
        cls.newer = make_candidate(cls.root / "newer", "2.39")

    def test_candidate_at_the_declared_floor_passes(self):
        result = preflight(self.at_floor)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("max GLIBC_2.17 within the declared floor GLIBC_2.17", result.stdout)

    def test_candidate_with_newer_glibc_requirement_fails(self):
        result = preflight(self.newer)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("GLIBC_2.39 exceeds the declared floor GLIBC_2.17", result.stdout)

    def test_candidate_for_a_different_machine_fails(self):
        other = next(arch for arch in SUPPORTED_ARCHES if arch != HOST_ARCH)
        result = preflight(self.at_floor, other)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("elf.architecture :: wrong architecture:", result.stdout)

    def test_preflight_does_not_run_executable_non_elf_inputs(self):
        canary = self.root / "candidate-ran"
        candidate = self.root / "script"
        candidate.write_text(f"#!/bin/sh\ntouch '{canary}'\n")
        candidate.chmod(0o755)
        result = preflight(candidate)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("not a 64-bit ELF file", result.stdout)
        self.assertFalse(canary.exists())

    def test_both_release_builder_entrypoints_reject_before_writing_staging(self):
        deb_arch = {"x86_64": "amd64", "aarch64": "arm64"}[HOST_ARCH]
        for product in ("nsh", "slint"):
            with self.subTest(product=product):
                output = self.root / f"{product}-output"
                env = {
                    **os.environ,
                    "APP_PRODUCT": product,
                    "APPIMAGE_ARCH": HOST_ARCH,
                    # A regression cannot make this test stage files, fetch
                    # assets or execute the pinned AppImage packaging tool.
                    "TMPDIR": str(self.root / "absent-temp-parent" / "temp"),
                    "PYTHONDONTWRITEBYTECODE": "1",
                }
                invocations = (
                    [LINUX / "deb/build-deb.sh", self.newer, "0.81.0", deb_arch, output],
                    [LINUX / "appimage/build-appimage.sh", self.newer, output / "test.AppImage"],
                )
                for script, *args in invocations:
                    with self.subTest(builder=script.name):
                        result = subprocess.run(
                            ["bash", str(script), *map(str, args)],
                            env=env,
                            capture_output=True,
                            text=True,
                            check=False,
                            timeout=15,
                        )
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertIn(
                            "GLIBC_2.39 exceeds the declared floor GLIBC_2.17", result.stdout
                        )
                        self.assertFalse(output.exists())

    def test_both_release_builders_default_to_the_selected_product_binary(self):
        cwd = self.root / "default-product"
        release = cwd / "target" / "release"
        release.mkdir(parents=True)
        products = ("nsh", "slint")
        for product in products:
            shutil.copy2(self.at_floor, release / f"infiltrator-{product}")

        # Run each builder's actual ELF preflight, but deny staging so
        # neither builder can fetch assets or run a packaging tool.
        builders = (LINUX / "deb/build-deb.sh", LINUX / "appimage/build-appimage.sh")
        blocked_tmp = cwd / "absent-stage-parent" / "tmp"
        for product in products:
            for builder in builders:
                with self.subTest(product=product, builder=builder.name):
                    result = subprocess.run(
                        ["bash", str(builder)],
                        cwd=cwd,
                        env={
                            **os.environ,
                            "APP_PRODUCT": product,
                            "APPIMAGE_ARCH": HOST_ARCH,
                            "TMPDIR": str(blocked_tmp),
                            "PYTHONDONTWRITEBYTECODE": "1",
                        },
                        capture_output=True,
                        text=True,
                        check=False,
                        timeout=15,
                    )
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertIn(
                        f"] target/release/infiltrator-{product} :: elf.binary ::", result.stdout
                    )
                    self.assertIn("mktemp:", result.stderr)


class LinuxVerifierEntryPoint(unittest.TestCase):
    def test_a_verdict_requires_an_artifact_or_candidate(self):
        result = subprocess.run(
            [sys.executable, "-B", str(VERIFIER), "--product", "nsh"],
            capture_output=True,
            text=True,
            check=False,
            timeout=15,
        )
        self.assertEqual(result.returncode, 2)
        self.assertNotIn("OK", result.stdout)
