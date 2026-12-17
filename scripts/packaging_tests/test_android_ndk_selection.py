"""Run the real flavor entry point against entirely synthetic NDK layouts."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
BUILDER = "scripts/android-slint-build.sh"
TOOLCHAIN = "scripts/android-toolchain.py"
GUARD = "scripts/quality/android-so-combination-guard.py"
PROPERTIES = "android/toolchain.properties"
FLAVORS = ("nsh", "slint")
TARGETS = (("arm64-v8a", "aarch64-linux-android"), ("x86_64", "x86_64-linux-android"))
BRIDGE = "libinfiltrator_android.so"

# One inert executable under each fixture tool name. It creates only marker
# bytes in the private tree, letting the actual Bash loop reach both ABIs.
FAKE_TOOL = r'''
from pathlib import Path
import json
import os
import sys

tool = Path(sys.argv[0]).name
argv = sys.argv[1:]
if tool == "llvm-nm":
    host = Path(argv[-1])
    assert host.read_bytes() == b"synthetic bridge, not an ELF\n"
    if host.parent.parent.parent.name == "nsh":
        print("Java_com_longbridge_nsh_Native_runRust\nJava_com_longbridge_nsh_Native_create\nJNI_OnLoad")
    else:
        assert host.parent.parent.parent.name == "slint"
        print("ANativeActivity_onCreate")
else:
    event = {"tool": tool, "argv": argv}
    if tool == "rustup":
        assert argv[:2] == ["target", "add"]
    else:
        assert tool == "cargo" and argv[0] == "build"
        target = argv[argv.index("--target") + 1]
        flag = "CARGO_TARGET_" + target.upper().replace("-", "_") + "_LINKER"
        event["linker"] = os.environ[flag]
        event["cc"] = os.environ["CC_" + target.replace("-", "_")]
        event["ar"] = os.environ["AR_" + target.replace("-", "_")]
        output = Path(os.environ["CARGO_TARGET_DIR"]) / target / "release/libinfiltrator_android.so"
        assert output.is_relative_to(os.environ["FIXTURE_ROOT"])
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(b"synthetic bridge, not an ELF\n")
    with open(os.environ["FIXTURE_LOG"], "a", encoding="utf-8") as file:
        file.write(json.dumps(event) + "\n")
'''


@unittest.skipUnless(os.name == "posix" and shutil.which("bash"), "requires Bash fixture executables")
class AndroidNdkSelection(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.pin = subprocess.check_output(
            [sys.executable, "-B", str(ROOT / TOOLCHAIN), "get", "android.ndk.version"],
            text=True, timeout=15,
        ).strip()
        prefix, last = cls.pin.rsplit(".", 1)
        cls.higher = f"{prefix}.{int(last) + 1}"

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.repo = self.root / "repo"
        self.tools = self.root / "tools"
        for directory in (self.tools, self.root / "home", self.root / "jdk"):
            directory.mkdir(parents=True)
        for name in (BUILDER, TOOLCHAIN, GUARD, PROPERTIES):
            destination = self.repo / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, destination)
        for name in ("rustup", "cargo"):
            self.fake_tool(self.tools / name)
        self.runs = 0

    def fake_tool(self, path):
        path.write_text("#!/usr/bin/env python3\n" + FAKE_TOOL, encoding="utf-8")
        path.chmod(0o755)

    def install(self, directory, revision=None, *, complete=True):
        directory.mkdir(parents=True)
        if revision is not None:
            (directory / "source.properties").write_bytes(
                f"# synthetic metadata\r\n  Pkg.Revision \t=  {revision}  \r\n".encode()
            )
        prebuilt = directory / "toolchains/llvm/prebuilt"
        prebuilt.mkdir(parents=True)
        if complete:
            tool_bin = prebuilt / "linux-x86_64/bin"
            tool_bin.mkdir(parents=True)
            self.fake_tool(tool_bin / "llvm-nm")
        return directory

    def sdk(self, label, *, pinned=True, extra_complete=True):
        sdk = self.root / label
        if pinned:
            self.install(sdk / "ndk" / self.pin, self.pin)
        self.install(sdk / "ndk" / self.higher, self.higher, complete=extra_complete)
        return sdk

    def local(self, key, path):
        (self.repo / "android/local.properties").write_bytes(
            f"! generated fixture\r\n\t {key} \t=  {path}  \r\n".encode()
        )

    def build(self, flavor, **locations):
        self.runs += 1
        log = self.root / f"tools-{self.runs}.jsonl"
        env = {
            "HOME": str(self.root / "home"), "JAVA_HOME": str(self.root / "jdk"),
            "PATH": f"{self.tools}:{os.environ.get('PATH', os.defpath)}", "LC_ALL": "C",
            "CARGO_TARGET_DIR": str(self.root / "targets"), "PYTHONDONTWRITEBYTECODE": "1",
            "FIXTURE_ROOT": str(self.root), "FIXTURE_LOG": str(log),
            **{key: str(value) for key, value in locations.items()},
        }
        args = [flavor] if flavor is not None else []
        result = subprocess.run(
            ["bash", str(self.repo / BUILDER), *args], cwd=self.root, env=env,
            check=False, capture_output=True, text=True, timeout=15,
        )
        called = [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []
        return result, called

    def assert_selected(self, call, flavor, ndk):
        result, called = call
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual([event["tool"] for event in called], ["rustup", "cargo"] * len(TARGETS))
        for index, (abi, target) in enumerate(TARGETS):
            rustup, cargo = called[index * 2:index * 2 + 2]
            tool_bin = ndk / "toolchains/llvm/prebuilt/linux-x86_64/bin"
            self.assertEqual(rustup["argv"], ["target", "add", target])
            self.assertEqual(cargo["argv"], [
                "build", "--locked", "--lib", "--release", "--target", target,
                "-p", "infiltrator-android", "--features", f"{flavor}-ui",
            ])
            self.assertEqual(cargo["linker"], str(tool_bin / f"{target}21-clang"))
            self.assertEqual(cargo["cc"], cargo["linker"])
            self.assertEqual(cargo["ar"], str(tool_bin / "llvm-ar"))
            artifact = self.repo / "android/app/src" / flavor / "jniLibs" / abi / BRIDGE
            self.assertEqual(artifact.read_bytes(), b"synthetic bridge, not an ELF\n")

    def assert_refused(self, call, message):
        result, called = call
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(message, result.stderr)
        self.assertEqual(called, [], "revision validation must precede Rustup and Cargo")

    def test_both_flavors_and_abis_select_the_pin_with_newer_ndks_present(self):
        for complete in (True, False):
            sdk = self.sdk(f"sdk-{complete}", extra_complete=complete)
            for flavor in FLAVORS:
                with self.subTest(flavor=flavor, newer_has_toolchain=complete):
                    self.assert_selected(self.build(flavor, ANDROID_SDK_ROOT=sdk),
                                         flavor, sdk / "ndk" / self.pin)

    def test_local_sdk_with_spaced_crlf_property_is_preferred_to_sdk_environment(self):
        local = self.sdk("preferred sdk")
        fallback = self.sdk("env-sdk")
        self.local("sdk.dir", local)
        self.assert_selected(self.build("nsh", ANDROID_HOME=fallback),
                             "nsh", local / "ndk" / self.pin)

    def test_explicit_precedence_uses_revision_instead_of_directory_basename(self):
        local = self.install(self.root / "local override", self.pin)
        env_root = self.install(self.root / "root override", self.pin)
        env_home = self.install(self.root / "home override", self.pin)
        self.local("ndk.dir", local)
        self.assert_selected(self.build("nsh", ANDROID_NDK_HOME=env_home, ANDROID_NDK_ROOT=env_root),
                             "nsh", env_home)
        self.assert_selected(self.build("slint", ANDROID_NDK_ROOT=env_root), "slint", env_root)
        self.assert_selected(self.build(None), "slint", local)

    def test_wrong_missing_or_unreadable_explicit_revision_never_falls_through(self):
        sdk = self.sdk("available-sdk")
        wrong = self.install(self.root / "wrong explicit", self.higher)
        absent = self.install(self.root / "missing metadata")
        invalid = self.install(self.root / "invalid metadata")
        (invalid / "source.properties").write_text("no properties here", encoding="utf-8")
        for flavor in FLAVORS:
            for location, ndk, expected in (
                ("ANDROID_NDK_HOME", wrong, "expected pinned"),
                ("ANDROID_NDK_ROOT", absent, "cannot verify NDK"),
                ("ANDROID_NDK_HOME", invalid, "cannot verify NDK"),
            ):
                with self.subTest(flavor=flavor, location=location, ndk=ndk.name):
                    self.assert_refused(self.build(flavor, ANDROID_SDK_ROOT=sdk, **{location: ndk}), expected)
        self.local("ndk.dir", wrong)
        self.assert_refused(self.build("nsh", ANDROID_SDK_ROOT=sdk), "expected pinned")

    def test_missing_exact_sdk_pin_and_lying_directory_fail_before_build(self):
        sdk = self.sdk("only newer installed", pinned=False)
        for flavor in FLAVORS:
            with self.subTest(flavor=flavor):
                self.assert_refused(self.build(flavor, ANDROID_SDK_ROOT=sdk), self.pin)
        self.install(sdk / "ndk" / self.pin, self.higher)
        self.assert_refused(self.build("nsh", ANDROID_SDK_ROOT=sdk), "expected pinned")

    def test_unknown_flavor_still_prints_usage_without_tools(self):
        result, called = self.build("retired")
        self.assertEqual(result.returncode, 2)
        self.assertIn("[nsh|slint]", result.stderr)
        self.assertEqual(called, [])
