"""Replay the Linux build manifest before either real packer stages files."""

from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest

from test_linux_candidate_preflight import make_candidate

ROOT = Path(__file__).resolve().parents[2]
BUILDER = ROOT / "packaging/linux/build-linux.sh"
BASH = shutil.which("bash")
HOST_ARCH = platform.machine()
DEB_ARCH = {"x86_64": "amd64", "aarch64": "arm64"}

# The real outer script writes the manifest. Only its two packaging subprocesses
# are intercepted; their marker files give the script something local to hash.
PACKER_STUB = r'''
import json
import os
from pathlib import Path
import sys

script, binary, *args = sys.argv[1:]
product = os.environ["APP_PRODUCT"]
assert product in ("nsh", "slint")
assert Path(binary).is_relative_to(os.environ["PACKAGE_FIXTURE"])
if script.endswith("/packaging/linux/deb/build-deb.sh"):
    version, arch, directory = args
    path = Path(directory) / f"infiltrator-{product}_{version}_{arch}.deb"
    event = ("deb", product, arch, binary, str(path))
elif script.endswith("/packaging/linux/appimage/build-appimage.sh"):
    (output,) = args
    path = Path(output)
    event = ("appimage", product, os.environ["APPIMAGE_ARCH"], binary, str(path))
else:
    raise SystemExit("unexpected fixture subprocess")
assert path.is_relative_to(os.environ["PACKAGE_FIXTURE"])
path.write_bytes(b"synthetic packer marker, not a package\n")
with open(os.environ["PACKER_TRACE"], "a", encoding="utf-8") as log:
    log.write(json.dumps(event) + "\n")
'''


@unittest.skipUnless(
    sys.platform == "linux" and HOST_ARCH in DEB_ARCH and BASH
    and shutil.which("cc") and shutil.which("readelf"),
    "requires Linux Bash, C compiler and readelf",
)
class LinuxBuildReplay(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.elf = make_candidate(Path(directory.name) / "elf", "2.17")

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.tools = self.root / "tools"
        self.tools.mkdir()
        self.env = {
            "PATH": os.environ.get("PATH", os.defpath), "HOME": str(self.root / "home"),
            "LC_ALL": "C", "PYTHONDONTWRITEBYTECODE": "1",
        }
        stub = self.tools / "bash"
        stub.write_text("#!/usr/bin/env python3\n" + PACKER_STUB, encoding="utf-8")
        stub.chmod(0o755)
        self.trace_file = self.root / "trace-shell"
        self.trace_file.write_text("set -x\n", encoding="utf-8")
        self.blocked = self.root / "absent-parent" / "staging"

    def record(self, product, arch, spaces):
        name = product + "-" + arch + (" with spaces" if spaces else "")
        root = self.root / name
        root.mkdir()
        binary = root / ("picked binary" if spaces else "binary")
        binary.write_bytes(self.elf.read_bytes() + product.encode())
        out = root / ("packed output" if spaces else "out")
        trace = root / "child.jsonl"
        result = subprocess.run(
            [BASH, str(BUILDER), "--product", product, "--arch", arch, "--binary", str(binary),
             "--out", str(out), "--skip-verify"],
            cwd=ROOT, capture_output=True, text=True, check=False, timeout=15,
            env={**self.env, "PATH": f"{self.tools}:{self.env['PATH']}",
                 "PACKAGE_FIXTURE": str(self.root), "PACKER_TRACE": str(trace)},
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        primary_arch = "aarch64" if arch == "arm64" else arch
        manifest = json.loads(next(out.glob("*-build.json")).read_bytes())
        self.assertEqual(manifest["product"], product)
        self.assertEqual(manifest["arch"], primary_arch)
        self.assertEqual(manifest["deb_arch"], DEB_ARCH[primary_arch])
        self.assertEqual(manifest["binary"], {"path": str(binary),
                                              "sha256": sha256(binary.read_bytes()).hexdigest()})
        artifacts = manifest["artifacts"]
        self.assertEqual([row["kind"] for row in artifacts], ["deb", "appimage"])
        self.assertEqual([json.loads(line) for line in trace.read_text().splitlines()], [
            ["deb", product, DEB_ARCH[primary_arch], str(binary), artifacts[0]["path"]],
            ["appimage", product, primary_arch, str(binary), artifacts[1]["path"]],
        ])
        return manifest, out

    def test_recorded_commands_reach_real_preflight_with_the_same_product_and_paths(self):
        for product in ("nsh", "slint"):
            for spaces in (False, True):
                with self.subTest(product=product, spaces=spaces):
                    manifest, out = self.record(product, HOST_ARCH, spaces)
                    for row in manifest["artifacts"]:
                        with self.subTest(kind=row["kind"]):
                            # No APP_PRODUCT or arch setting is inherited at replay.
                            result = subprocess.run(
                                [BASH, "-c", row["command"]],
                                cwd=ROOT, capture_output=True, text=True, check=False, timeout=15,
                                env={**self.env, "BASH_ENV": str(self.trace_file),
                                     "TMPDIR": str(self.blocked)},
                            )
                            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                            self.assertIn("mktemp:", result.stderr, result.stderr)
                            self.assertIn(f"+ APP_BIN=infiltrator-{product}", result.stderr)
                            self.assertIn(f"+ APP_PKG=infiltrator-{product}", result.stderr)
                            self.assertIn("elf.glibc_floor :: max GLIBC_2.17 within", result.stdout)
                            argv = shlex.split(row["command"])
                            self.assertIn(manifest["binary"]["path"], argv)
                            self.assertEqual(argv[-1], str(out) if row["kind"] == "deb" else row["path"])
                            self.assertEqual(
                                Path(row["path"]).read_bytes(), b"synthetic packer marker, not a package\n"
                            )
                            self.assertFalse(self.blocked.exists())

    def test_arm64_manifest_records_both_arch_spellings_without_packaging(self):
        manifest, out = self.record("slint", "arm64", spaces=True)
        deb, appimage = manifest["artifacts"]
        binary, version = manifest["binary"]["path"], manifest["version"]
        self.assertEqual(shlex.split(deb["command"]), [
            "env", "APP_PRODUCT=slint", "bash", "packaging/linux/deb/build-deb.sh",
            binary, version, "arm64", str(out),
        ])
        self.assertEqual(shlex.split(appimage["command"]), [
            "env", "APP_PRODUCT=slint", "APPIMAGE_ARCH=aarch64", "bash",
            "packaging/linux/appimage/build-appimage.sh", binary, appimage["path"],
        ])
