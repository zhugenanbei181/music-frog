"""Black-box contract tests: synthetic ZIPs and recording fake tools only, never a device."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from zipfile import ZipFile

SOURCE = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(SOURCE / "scripts"))
from product_identity import get_value, read_properties

IDENTITY = read_properties()
NS = IDENTITY["android.namespace"]
SCRIPT = "scripts/blocked/arm64-device-evidence.sh"
FAKE_ADB = r"""
import hashlib, json, os, pathlib, sys, zipfile
base = pathlib.Path(os.environ["STUB_STATE"])
args = sys.argv[1:]
with (base / "trace").open("a") as out:
    print(json.dumps(args), file=out)
serial = os.environ.get("STUB_SERIAL", "fixture-usb")
mode = os.environ.get("STUB_FAIL", "")
if args[:2] == ["-s", serial]:
    args = args[2:]
if args == ["get-state"]:
    print("device")
elif args == ["get-serialno"]:
    print(serial)
elif args[:2] == ["shell", "getprop"]:
    print({"ro.kernel.qemu": "1" if mode == "qemu" else "", "ro.boot.qemu": "1" if mode == "boot-qemu" else "",
           "ro.product.cpu.abi": "x86_64" if mode == "x86" else "arm64-v8a",
           "ro.product.model": "fixture", "ro.build.version.sdk": "36",
           "ro.build.version.release": "fixture", "ro.build.fingerprint": "fixture"}.get(args[2], ""))
elif args[:2] == ["install", "-r"]:
    apk = pathlib.Path(args[-1])
    with zipfile.ZipFile(apk) as z:
        flavor = z.read("fixture/flavor").decode()
    if mode == "install-" + flavor:
        print("Failure"); sys.exit(1)
    (base / flavor).write_text(hashlib.sha256(apk.read_bytes()).hexdigest())
    print("Failure" if mode == "install-text-" + flavor else "Success")
elif args[:3] == ["shell", "pm", "path"]:
    flavor = args[3].split(".")[-1]
    print("package:/data/app/fixture-" + flavor + "/base.apk")
elif args[:3] == ["shell", "toybox", "sha256sum"]:
    flavor = args[-1].split("/")[-2].split("-")[-1]
    digest = "0"*64 if mode == "wrong-installed-" + flavor else (base / flavor).read_text()
    print(digest + "  " + args[-1])
elif args[:3] == ["shell", "am", "start"]:
    flavor = args[-1].split("/")[0].split(".")[-1]
    if mode == "launch-" + flavor:
        print("Error: synthetic launch rejected")
    else:
        component = "synthetic/OtherActivity" if mode == "other-activity-" + flavor else args[-1]
        print("Status: ok\nActivity: " + component)
elif args[:2] == ["shell", "pidof"]:
    flavor = args[2].split(".")[-1]
    if mode == "pid-" + flavor:
        sys.exit(1)
    print("321" if flavor == "nsh" else "654")
elif args[:2] == ["shell", "am"] or args[:2] == ["shell", "input"]:
    pass
elif args[:2] == ["shell", "dumpsys"] or args[0] == "logcat":
    print("fixture")
else:
    print("unhandled fake adb argument", args, file=sys.stderr); sys.exit(1)
"""


def executable(path, source):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(source)
    path.chmod(0o755)


def elf(machine):
    # Non-runnable header and program table only.
    data = bytearray(120)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HH", data, 16, 3, machine)
    struct.pack_into("<Q", data, 32, 64)
    struct.pack_into("<HH", data, 54, 56, 1)
    struct.pack_into("<IIQQQQQQ", data, 64, 1, 0, 0, 0, 0, len(data), len(data), 16384)
    return bytes(data)


class DeviceEvidenceCLI(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.repo = self.root / "repo"
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.state = self.root / "state"
        self.state.mkdir()
        self.evidence = self.root / "evidence"
        files = [SCRIPT, "scripts/blocked/lib.sh", "scripts/product_identity.py",
                 "scripts/generate_windows_installers.py", "scripts/quality/android-product-identity-guard.py",
                 "scripts/android/verify-debug-apks.py", "android/toolchain.properties",
                 "product-identity.properties", "Cargo.toml"]
        helper = "scripts/android/arm64_device_candidate.py"
        if (SOURCE / helper).exists():  # same test against pre-fix and post-fix entry points
            files.append(helper)
        for name in files:
            target = self.repo / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(SOURCE / name, target)
        for name in ("bash", "sh", "dirname", "mkdir", "tr", "cut", "tail", "grep", "awk", "sort",
                     "sed", "date", "unzip", "od", "basename", "rm", "rmdir", "cat", "sha256sum",
                     "mktemp", "cp", "stat", "seq", "head", "chmod"):
            (self.bin / name).symlink_to(shutil.which(name) or self.fail(f"Missing host {name}"))
        executable(self.bin / "python3", f"""#!/bin/sh
case "$1" in
  */check-blocked-coverage.py) [ "$STUB_FAIL" != board ]; exit $? ;;
  scripts/android-toolchain.py|scripts/quality/android-product-identity-guard.py|scripts/quality/android-manifest-contract-guard.py) exit 0 ;;
esac
exec '{sys.executable}' "$@"
""")
        executable(self.bin / "git", """#!/bin/sh
case "$*" in
    "rev-parse HEAD") echo abcdef ;;
    *%ct*) echo 1 ;;
    *%cI*) echo 1970-01-01T00:00:01+00:00 ;;
    *) exit 1 ;;
esac
""")
        executable(self.bin / "sleep", "#!/bin/sh\nexit 0\n")
        executable(self.bin / "adb", "#!" + sys.executable + "\n" + FAKE_ADB)
        sdk = self.root / "sdk"
        pins = dict(line.split("=", 1) for line in (self.repo / "android/toolchain.properties").read_text().splitlines()
                    if line and not line.startswith("#") and "=" in line)
        build_tools = sdk / "build-tools" / pins["android.build.tools"]
        executable(build_tools / "aapt", "#!" + sys.executable + """
import sys, zipfile
assert sys.argv[1:3] == ["dump", "badging"]
with zipfile.ZipFile(sys.argv[-1]) as z:
    print(z.read("fixture/badging").decode())
""")
        executable(build_tools / "apksigner", "#!" + sys.executable + """
import sys, zipfile
assert sys.argv[1] == "verify"
with zipfile.ZipFile(sys.argv[-1]) as z:
    sys.exit(0 if "fixture/signed" in z.namelist() else 1)
""")
        self.env = {"PATH": str(self.bin), "HOME": str(self.root), "TMPDIR": str(self.root),
                    "PYTHONDONTWRITEBYTECODE": "1", "LC_ALL": "C",
                    "ANDROID_HOME": str(sdk), "BLOCKED_EVIDENCE_ROOT": str(self.evidence),
                    "STUB_STATE": str(self.state)}

    def apk(self, path_flavor, *, actual=None, split="arm64-v8a", wrong_machine=False, signed=True, launcher=None):
        actual = actual or path_flavor
        path = self.repo / f"android/app/build/outputs/apk/{path_flavor}/debug/app-{path_flavor}-{split}-debug.apk"
        path.parent.mkdir(parents=True, exist_ok=True)
        pkg = IDENTITY[f"{actual}.application_id"]
        launch = launcher or NS + IDENTITY[f"{actual}.launcher_activity"]
        with ZipFile(path, "w") as z:
            z.writestr("fixture/flavor", actual)
            if signed:
                z.writestr("fixture/signed", "")
            z.writestr("fixture/badging", (
                f"package: name='{pkg}' versionCode='{get_value(IDENTITY, actual + '.version_code')}' "
                f"versionName='{IDENTITY['version.name']}'\n"
                f"launchable-activity: name='{launch}' label='' icon=''\n"
                f"application-label:'{IDENTITY[actual + '.display_name']}'\n"
                "application-icon-320:'res/icon.png'\n"
            ))
            z.writestr("res/icon.png", (SOURCE / "crates/infiltrator-shared/assets/product/icon-android-xhdpi.png").read_bytes())
            for abi in (["arm64-v8a", "x86_64"] if split == "universal" else [split]):
                machine = 183 if abi == "arm64-v8a" and not wrong_machine else 62
                for lib in ("libmihomo.so", "libinfiltrator_android.so", "libjnidispatch.so"):
                    z.writestr("lib/" + abi + "/" + lib, elf(machine))
        return path

    def cli(self, *args, fail="", serial="fixture-usb"):
        return subprocess.run([str(self.bin / "bash"), SCRIPT, *map(str, args)], cwd=self.repo,
                              env={**self.env, "STUB_FAIL": fail, "STUB_SERIAL": serial, "ANDROID_SERIAL": serial},
                              capture_output=True, text=True, timeout=20)

    def trace(self):
        trace = self.state / "trace"
        return [json.loads(line) for line in trace.read_text().splitlines()] if trace.exists() else []

    def test_mislabelled_explicit_apk_not_installed_or_launched(self):
        path = self.apk("slint", actual="nsh")
        result = self.cli("--flavor", "slint", "--apk", path)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.trace(), self.trace())

    def test_dry_run_is_off_device_even_with_adb_on_path(self):
        self.apk("nsh")
        self.apk("slint", split="universal")
        result = self.cli("--dry-run", "--strict")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(self.trace(), self.trace())
        self.assertFalse(list(self.evidence.rglob("report.md")))
        self.assertIn("PENDING", result.stdout)

    def test_all_needs_both_candidates_before_any_adb(self):
        self.apk("slint")
        result = self.cli()
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertFalse(self.trace(), self.trace())

    def test_registered_candidates_are_individually_installed_read_back_and_scoped(self):
        candidates = [self.apk("nsh"), self.apk("slint", split="universal")]
        result = self.cli()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        trace = self.trace()
        bound = [args[2:] for args in trace if args[:2] == ["-s", "fixture-usb"]]
        self.assertEqual(len(bound), len(trace), trace)
        self.assertEqual(len([cmd for cmd in bound if cmd[:2] == ["install", "-r"]]), 2)
        self.assertCountEqual([cmd[-1] for cmd in bound if cmd[:3] == ["shell", "am", "start"]],
                              [f"{IDENTITY[f+'.application_id']}/{NS}{IDENTITY[f+'.launcher_activity']}" for f in ("nsh", "slint")])
        for cmd in bound:
            if cmd[0] == "logcat":
                self.assertTrue(any(arg.startswith("--pid=") for arg in cmd), cmd)
        report, = self.evidence.rglob("report.md")
        body = report.read_text()
        self.assertIn("startup-observed", body)
        self.assertNotIn("STATUS: pass", body)
        for apk in candidates:
            self.assertIn(hashlib.sha256(apk.read_bytes()).hexdigest(), body)

    def test_one_old_process_cannot_complete_the_selected_set(self):
        self.apk("nsh", split="universal")
        self.apk("slint", split="universal")
        for mode in ("install-slint", "install-text-slint", "pid-slint", "launch-slint",
                     "other-activity-slint", "wrong-installed-slint"):
            with self.subTest(mode=mode):
                result = self.cli(fail=mode)
                self.assertNotEqual(result.returncode, 0, result.stdout)
                for report in self.evidence.rglob("report.md"):
                    self.assertNotIn("startup-observed", report.read_text())

    def test_refuses_retired_or_ambiguous_selectors_before_adb(self):
        path = self.apk("nsh")
        for args in (("--flavor", "compose"), ("--flavor", "bevy"), ("--flavor", "all", "--apk", path),
                     ("--apk", path), ("--flavor",), ("--lifecycle-cycles", "-1")):
            with self.subTest(args=args):
                self.assertEqual(self.cli(*args).returncode, 2)
                self.assertFalse(self.trace())

    def test_preflight_failures_do_not_mutate_device(self):
        path = self.apk("nsh")
        args = ("--flavor", "nsh", "--apk", path)
        self.assertNotEqual(self.cli(*args, fail="board").returncode, 0)
        self.assertFalse(self.trace())
        for bad_apk in (dict(signed=False), dict(wrong_machine=True), dict(launcher=NS+".SlintActivity"),
                        dict(split="x86_64")):
            with self.subTest(bad_apk=bad_apk):
                path = self.apk("nsh", **bad_apk)
                self.assertNotEqual(self.cli("--flavor", "nsh", "--apk", path).returncode, 0)
                self.assertFalse(self.trace())
        path = self.apk("nsh")
        os.utime(path, (0, 0))
        self.assertNotEqual(self.cli(*args).returncode, 0)
        self.assertFalse(self.trace())

    def test_lifecycle_sampling_and_new_run_cannot_reuse_a_success(self):
        self.apk("nsh")
        first = self.cli("--flavor", "nsh", "--lifecycle-cycles", "2")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        sample, = self.evidence.rglob("lifecycle-cycles.txt")
        self.assertIn("cycle=2 pid=321", sample.read_text())
        before = {p.parent for p in self.evidence.rglob("device-plan.md")}
        failed = self.cli("--flavor", "nsh", fail="wrong-installed-nsh")
        self.assertNotEqual(failed.returncode, 0)
        new_run, = {p.parent for p in self.evidence.rglob("device-plan.md")} - before
        self.assertIn("STATUS: incomplete", (new_run / "report.md").read_text())
        self.assertFalse((new_run / "nsh/launch.txt").exists())
        self.assertFalse(any(new_run.rglob("*.apk")))

    def test_wrong_transport_or_abi_never_installs(self):
        self.apk("nsh")
        for serial, mode in (("", ""), ("emulator-5554", ""), ("fixture-usb", "qemu"), ("fixture-usb", "boot-qemu"),
                             ("fixture-usb", "x86")):
            with self.subTest(serial=serial, mode=mode):
                result = self.cli("--flavor", "nsh", serial=serial, fail=mode)
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertFalse(any("install" in argv for argv in self.trace()))


if __name__ == "__main__":
    unittest.main()
