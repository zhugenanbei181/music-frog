"""Keep the 0.80 product identity independent from the platform triple."""
import importlib.util
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
spec = importlib.util.spec_from_file_location("generate_manifest", SCRIPTS / "generate-release-manifest.py")
manifest = importlib.util.module_from_spec(spec)
spec.loader.exec_module(manifest)


class ManifestProducts(unittest.TestCase):
    def test_every_package_selects_exact_product(self):
        registry = manifest.read_properties()
        for ui in ("nsh", "slint"):
            prefix = registry[f"desktop.{ui}.release_artifact_prefix"]
            for suffix in ("-0.81.0-linux-x86_64.AppImage", "-Setup-0.81.0-x64.exe", "-Android-universal.apk"):
                self.assertEqual(manifest.product_for(prefix + suffix, registry), ui)
            self.assertEqual(manifest.product_for(f"infiltrator-{ui}_0.81.0_arm64.deb", registry), ui)
        for unknown in ("Infiltrator-0.81.zip", "Infiltrator-NSHfake-win.zip", "Infiltrator-Bevy-0.71.zip"):
            self.assertEqual(manifest.product_for(unknown, registry), "unknown")

    def test_appimage_architecture_is_not_assumed(self):
        for arch in ("aarch64", "x86_64"):
            target = manifest.infer_target_info(f"Infiltrator-NSH-0.81.0-linux-{arch}.AppImage")
            self.assertEqual(target["target_triple"], f"{arch}-unknown-linux-gnu")
