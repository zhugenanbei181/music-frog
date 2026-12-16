"""Independent boundary tests for local Android APK verification."""

from __future__ import annotations

from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("verify_debug_apks", ROOT / "scripts/android/verify-debug-apks.py")
assert SPEC is not None and SPEC.loader is not None
VERIFY = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFY)
PINS = {"android.min.sdk": "29", "android.target.sdk": "36"}
IDENTITY = {
    "android.namespace": "com.musicfrog.infiltrator",
    "nsh.application_id": "com.musicfrog.infiltrator.nsh",
    "nsh.launcher_activity": ".NshActivity",
}
MANIFEST = """
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.musicfrog.infiltrator.nsh">
    <uses-sdk android:minSdkVersion="29" android:targetSdkVersion="36"/>
    <application android:debuggable="true" android:extractNativeLibs="true">
        <activity android:name=".NshActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN"/>
                <category android:name="android.intent.category.LAUNCHER"/>
            </intent-filter>
        </activity>
        <service android:name=".MihomoControlService" android:process=":vpn" android:exported="false"/>
        <service android:name=".MihomoVpnService" android:process=":vpn" android:exported="true"
            android:permission="android.permission.BIND_VPN_SERVICE"/>
    </application>
</manifest>
"""


def elf(machine: int, align: int, file_size: int = 120) -> bytes:
    """A program-header fixture, not an executable or an APK receipt."""
    data = bytearray(120)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HH", data, 16, 3, machine)
    struct.pack_into("<Q", data, 32, 64)
    struct.pack_into("<HH", data, 54, 56, 1)
    struct.pack_into("<IIQQQQQQ", data, 64, 1, 0, 0, 0, 0, file_size, file_size, align)
    return bytes(data)


class AndroidApkBoundary(unittest.TestCase):
    def test_manifest_must_keep_launcher_and_vpn_service_private_owner(self):
        self.assertEqual(VERIFY.manifest_problems(MANIFEST, "nsh", IDENTITY, PINS), [])
        for before, after in (
            (".NshActivity", ".SlintActivity"),
            ('android:process=":vpn"', 'android:process=":ui"'),
            ('android:name=".MihomoControlService" android:process=":vpn" android:exported="false"',
             'android:name=".MihomoControlService" android:process=":vpn" android:exported="true"'),
            ("BIND_VPN_SERVICE", "INTERNET"),
            ('android:extractNativeLibs="true"', 'android:extractNativeLibs="false"'),
        ):
            with self.subTest(before=before):
                self.assertTrue(VERIFY.manifest_problems(MANIFEST.replace(before, after), "nsh", IDENTITY, PINS))

    def test_elf_machine_and_page_layout_are_assessed_independently(self):
        self.assertTrue(VERIFY.elf_facts(elf(183, 16384), "arm64-v8a")["load_layout_16k"])
        self.assertFalse(VERIFY.elf_facts(elf(62, 4096), "x86_64")["load_layout_16k"])
        with self.assertRaisesRegex(ValueError, "expected x86_64"):
            VERIFY.elf_facts(elf(183, 16384), "x86_64")
        with self.assertRaisesRegex(ValueError, "extends past"):
            VERIFY.elf_facts(elf(62, 4096, file_size=300), "x86_64")

    def test_packaged_native_matrix_rejects_missing_and_retired_drivers(self):
        with ZipFile(io.BytesIO(), "w") as package:
            for name in (VERIFY.HOST, VERIFY.ENGINE, VERIFY.JNI):
                package.writestr(f"lib/x86_64/{name}", b"x")
            self.assertIn("x86_64", VERIFY.archive_native(package, {"x86_64"}))
            with self.assertRaisesRegex(ValueError, "Expected APK ABIs"):
                VERIFY.archive_native(package, {"x86_64", "arm64-v8a"})
            package.writestr("lib/x86_64/libnsh.so", b"x")
            with self.assertRaisesRegex(ValueError, "different native library set"):
                VERIFY.archive_native(package, {"x86_64"})

    def test_nsh_dex_requires_both_launcher_and_official_java_view(self):
        with ZipFile(io.BytesIO(), "w") as package:
            package.writestr("classes.dex", b"dex\nLcom/musicfrog/infiltrator/NshActivity;\0")
            self.assertTrue(VERIFY.dex_problems(package, "nsh", IDENTITY["android.namespace"]))
            package.writestr("classes2.dex", b"dex\nLcom/longbridge/nsh/NshView;\0")
            self.assertEqual(VERIFY.dex_problems(package, "nsh", IDENTITY["android.namespace"]), [])
            self.assertTrue(VERIFY.dex_problems(package, "slint", IDENTITY["android.namespace"]))



class SingleApkCli(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.arm = self.fixture("arm64-v8a")

    def fixture(self, abi: str) -> Path:
        target = self.root / "nsh" / "debug" / f"app-nsh-{abi}-debug.apk"
        target.parent.mkdir(exist_ok=True, parents=True)
        # Only a routing/matrix fixture. The production inspector verifies
        # signed APK contents, manifests, DEX, ELF and exact engine bytes.
        with ZipFile(target, "w") as package:
            for name in (VERIFY.HOST, VERIFY.ENGINE, VERIFY.JNI):
                package.writestr(f"lib/{abi}/{name}", b"x")
        return target

    @staticmethod
    def inspect_fixture(apk: Path, flavor: str, abis: set[str], *args):
        with ZipFile(apk) as package:
            VERIFY.archive_native(package, abis)
        return {"apk": apk.name, "flavor": flavor, "native": {}}

    def run_cli(self, *args: str) -> tuple[int, str, str]:
        output, errors = io.StringIO(), io.StringIO()
        with patch.object(VERIFY, "inspect", side_effect=self.inspect_fixture):
            with redirect_stdout(output), redirect_stderr(errors):
                result = VERIFY.main(["--sdk", str(self.root), *args])
        return result, output.getvalue(), errors.getvalue()

    def test_single_apk_rejects_an_abi_mismatch(self) -> None:
        result, output, errors = self.run_cli(
            "--apk", str(self.arm), "--abi", "x86_64", "--flavor", "nsh",
        )
        self.assertEqual(result, 1)
        self.assertEqual(output, "")
        self.assertIn("Expected APK ABIs", errors)

    def test_default_mode_requires_all_three_artifacts(self) -> None:
        result, output, errors = self.run_cli("--apks", str(self.root), "--flavor", "nsh")
        self.assertEqual(result, 1)
        self.assertEqual(output, "")
        self.assertIn("app-nsh-x86_64-debug.apk", errors)

        self.fixture("x86_64")
        result, output, errors = self.run_cli("--apks", str(self.root), "--flavor", "nsh")
        self.assertEqual(result, 1)
        self.assertEqual(output, "")
        self.assertIn("app-nsh-universal-debug.apk", errors)

    def test_explicit_single_apk_only_claims_package_evidence(self) -> None:
        result, output, errors = self.run_cli(
            "--apk", str(self.arm), "--abi", "arm64-v8a", "--flavor", "nsh",
        )
        self.assertEqual(result, 0, errors)
        self.assertEqual(json.loads(output)["evidence_class"], "package-only")

    def test_single_apk_requires_explicit_abi_and_one_flavor(self) -> None:
        for rest in (["--abi", "arm64-v8a"], ["--flavor", "nsh"],
                     ["--abi", "arm64-v8a", "--flavor", "nsh", "--flavor", "slint"]):
            with self.subTest(rest=rest), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
                self.run_cli("--apk", str(self.arm), *rest)
            self.assertEqual(error.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
