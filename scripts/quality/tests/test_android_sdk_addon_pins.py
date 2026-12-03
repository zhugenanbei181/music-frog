"""REL-0771: SDK add-on revisions must be pinned and verified where installed.

The API/ABI remain the semantic facts. platform-tools, the emulator and the
API 36 AOSP x86_64 image are reviewed stable-channel revisions; this test
proves the pins are consumed by CI/local scripts and that the post-install
check reads the installed `source.properties` rather than trusting sdkmanager.
"""

import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "android_toolchain", ROOT / "scripts" / "android-toolchain.py"
)
TOOLCHAIN = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = TOOLCHAIN
SPEC.loader.exec_module(TOOLCHAIN)


VALUES = {
    "android.platform.tools.revision": "1.2.3",
    "android.emulator.revision": "4.5.6",
    "android.emulator.api": "36",
    "android.emulator.image": "default;x86_64",
    "android.emulator.image.revision": "2",
}


def write_properties(path: Path, **entries: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        "".join(f"{key}={value}\n" for key, value in entries.items()), encoding="utf-8"
    )


class AndroidSdkAddonPinTests(unittest.TestCase):
    def test_device_path_accepts_matching_emulator_and_image(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties",
                **{"Pkg.Revision": VALUES["android.platform.tools.revision"]},
            )
            write_properties(
                sdk / "emulator" / "source.properties",
                **{"Pkg.Revision": VALUES["android.emulator.revision"]},
            )
            write_properties(
                sdk / "system-images" / "android-36" / "default" / "x86_64" / "source.properties",
                **{
                    "Pkg.Revision": "2",
                    "AndroidVersion.ApiLevel": "36",
                    "SystemImage.TagId": "default",
                    "SystemImage.Abi": "x86_64",
                },
            )
            checks = TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk, require_emulator=True)
            self.assertEqual(len(checks), 2)

    def test_non_emulator_path_needs_only_platform_tools(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties",
                **{"Pkg.Revision": VALUES["android.platform.tools.revision"]},
            )
            checks = TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk)
            self.assertEqual(len(checks), 1)

    def test_non_emulator_path_ignores_an_independently_installed_emulator(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties",
                **{"Pkg.Revision": VALUES["android.platform.tools.revision"]},
            )
            write_properties(
                sdk / "emulator" / "source.properties", **{"Pkg.Revision": "0.0.1"}
            )
            TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk, require_emulator=False)

    def test_installed_platform_tools_revision_is_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties", **{"Pkg.Revision": "1.0.0"}
            )
            with self.assertRaisesRegex(ValueError, "platform-tools revision"):
                TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk)

    def test_device_path_requires_emulator_and_image_metadata(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties",
                **{"Pkg.Revision": VALUES["android.platform.tools.revision"]},
            )
            with self.assertRaisesRegex(ValueError, "device tests require"):
                TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk, require_emulator=True)

    def test_a_drifted_system_image_revision_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory)
            write_properties(
                sdk / "platform-tools" / "source.properties",
                **{"Pkg.Revision": VALUES["android.platform.tools.revision"]},
            )
            write_properties(
                sdk / "emulator" / "source.properties",
                **{"Pkg.Revision": VALUES["android.emulator.revision"]},
            )
            write_properties(
                sdk / "system-images" / "android-36" / "default" / "x86_64" / "source.properties",
                **{
                    "Pkg.Revision": "1",
                    "AndroidVersion.ApiLevel": "36",
                    "SystemImage.TagId": "default",
                    "SystemImage.Abi": "x86_64",
                },
            )
            with self.assertRaisesRegex(ValueError, "system image Pkg.Revision"):
                TOOLCHAIN.verify_sdk_addon_revisions(VALUES, sdk, require_emulator=True)


class AndroidSdkAddonConsumerTests(unittest.TestCase):
    def test_no_consumer_duplicates_the_reviewed_revisions_as_literals(self) -> None:
        values = TOOLCHAIN.read_properties()
        consumers = (
            ROOT / ".github" / "workflows" / "android.yml",
            ROOT / ".github" / "workflows" / "release.yml",
            ROOT / "scripts" / "android-emulator-tests.sh",
        )
        for path in consumers:
            content = path.read_text(encoding="utf-8")
            for revision in (
                values["android.platform.tools.revision"],
                values["android.emulator.revision"],
            ):
                self.assertNotIn(
                    revision,
                    content,
                    f"{path.name} hard-codes the reviewed revision {revision}",
                )

    def test_consumers_install_stable_channel_packages_by_their_repository_ids(self) -> None:
        for path in (".github/workflows/android.yml", ".github/workflows/release.yml",
                     "scripts/android-emulator-tests.sh"):
            with self.subTest(path=path):
                content = (ROOT / path).read_text(encoding="utf-8")
                self.assertIn("--channel=0 --install", content)
                self.assertIn('"platform-tools"', content)
                self.assertNotIn('"platform-tools;', content)
                self.assertNotIn('"emulator;', content)

    def test_ci_passes_emulator_flag_only_for_device_runs(self) -> None:
        workflow = (ROOT / ".github" / "workflows" / "android.yml").read_text(encoding="utf-8")
        self.assertIn(
            "${{ inputs.run_emulator != false && '--emulator' || '' }}", workflow
        )
        check = workflow.index("python3 scripts/android-toolchain.py check")
        self.assertLess(workflow.index("name: Setup Rust toolchain"), check)
        self.assertLess(workflow.index("name: Setup Android NDK"), check)
        script = (ROOT / "scripts" / "android-emulator-tests.sh").read_text(encoding="utf-8")
        self.assertIn("check --emulator", script)
        self.assertIn("else\n    python3 \"$REPO_ROOT/scripts/android-toolchain.py\" check", script)


if __name__ == "__main__":
    unittest.main()
