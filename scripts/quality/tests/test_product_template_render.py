"""Verify product metadata templates render from the central identity source."""

from pathlib import Path
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parents[2]
ROOT = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

from product_identity import read_properties, render_template


class ProductTemplateRenderTests(unittest.TestCase):
    def test_nsh_linux_launcher_keeps_its_own_registered_identity(self):
        template = (ROOT / "packaging/linux/appimage/infiltrator-nsh.desktop").read_text(
            encoding="utf-8"
        )
        rendered = render_template(template, read_properties())
        self.assertIn("Name=Shell", rendered)
        self.assertIn("Exec=infiltrator-nsh %U", rendered)
        self.assertIn("Icon=infiltrator-nsh", rendered)
        self.assertIn("x-scheme-handler/infiltrator-nsh;", rendered)

    def test_slint_linux_launcher_keeps_its_own_registered_identity(self):
        template = (ROOT / "packaging/linux/appimage/infiltrator-slint.desktop").read_text(
            encoding="utf-8"
        )
        rendered = render_template(template, read_properties())
        self.assertIn("Name=Lumen", rendered)
        self.assertIn("Exec=infiltrator-slint %U", rendered)
        self.assertIn("Icon=infiltrator-slint", rendered)
        self.assertIn("x-scheme-handler/infiltrator-slint;", rendered)

    def test_unknown_placeholder_fails_closed(self):
        with self.assertRaisesRegex(ValueError, "unknown product identity placeholder"):
            render_template("Name=@desktop.future.display_name@", read_properties())


if __name__ == "__main__":
    unittest.main()
