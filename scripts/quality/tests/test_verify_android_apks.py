"""Independent boundary tests for local Android APK verification."""

from __future__ import annotations

import importlib.util
import io
from pathlib import Path
import struct
import unittest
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


if __name__ == "__main__":
    unittest.main()
