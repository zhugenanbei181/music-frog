import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image

import capture_native_smoke as smoke


class NativeSmokeToolTests(unittest.TestCase):
    def test_product_environment_does_not_inherit_user_sessions_or_proxies(self):
        with tempfile.TemporaryDirectory() as tmp:
            scratch = Path(tmp) / "isolated"
            with patch.dict(os.environ, {
                "HOME": "/some/user", "HTTP_PROXY": "https://env.proxy.test",
                "DISPLAY": ":0", "WAYLAND_DISPLAY": "wayland-user",
                "DBUS_SESSION_BUS_ADDRESS": "unix:path=/real",
                "GITHUB_TOKEN": "not-allowed", "MIHOMO_HOME": "/real/core",
            }):
                env = smoke.runtime_environment(scratch)
            for key in ("HTTP_PROXY", "DISPLAY", "WAYLAND_DISPLAY", "GITHUB_TOKEN"):
                self.assertNotIn(key, env)
            for key in ("HOME", "XDG_RUNTIME_DIR", "MIHOMO_HOME"):
                self.assertTrue(Path(env[key]).is_relative_to(scratch))
            self.assertEqual(env["DBUS_SESSION_BUS_ADDRESS"], "disabled:")

    def test_native_geometry_has_exact_dimensions(self):
        self.assertEqual(smoke.window_size("x\n  Width: 1180\n  Height: 780\n"), (1180, 780))
        self.assertIsNone(smoke.window_size("  Width: 1180\n  geometry 1180x780\n"))

    def test_full_canvas_rejects_a_new_window_showing_only_the_old_buffer(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "frame.png"
            shot = Image.new("RGB", (20, 20))
            shot.paste((38, 38, 38), (0, 0, 10, 10))
            shot.save(path)
            self.assertFalse(smoke.fully_painted(path, (20, 20)))
            shot.paste((38, 38, 38), (0, 0, 20, 20))
            shot.save(path)
            self.assertTrue(smoke.fully_painted(path, (20, 20)))
            self.assertFalse(smoke.fully_painted(path, (10, 10)))

    def test_median_classifies_observed_theme_not_fixture_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "frame.png"
            for value, expected in ((32, "dark"), (128, "unclear"), (235, "light")):
                Image.new("L", (32, 32), value).save(path)
                self.assertEqual(smoke.theme_observation(path),
                                 {"appearance": expected, "content_luma_median": value})

    def test_regression_requires_four_unchanged_receipts_and_counts_changed_pixels(self):
        with tempfile.TemporaryDirectory() as tmp:
            old = Path(tmp) / "baseline"
            out = Path(tmp) / "candidate"
            old.mkdir()
            out.mkdir()
            base = {"kind": smoke.KIND, "product_line": "0.80", "theme": "dark", "dpi": 96,
                    "font_sha256": {}, "scenario": "startup", "fixture_sha256": "abc",
                    "capture_stack": {}, "frames": []}
            for surface in smoke.SURFACE_PACKAGES:
                for viewport in smoke.VIEWPORTS:
                    file = f"{surface}-{viewport}.png"
                    img = Image.new("RGB", (2, 2))
                    img.save(old / file)
                    img.putpixel((0, 0), (1, 0, 0))
                    img.save(out / file)
                    base["frames"].append({"surface": surface, "viewport": viewport, "png": file,
                                           "png_sha256": smoke.product_build.digest(old / file)})
            receipt = old / "receipt.json"
            receipt.write_text(json.dumps(base))
            comparison = smoke.compare(receipt, out, base, 0.2)
            self.assertEqual([row["pixel_difference_fraction"] for row in comparison], [0.25] * 4)
            self.assertTrue(all(not row["within_limit"] for row in comparison))
            (old / base["frames"][0]["png"]).write_bytes(b"stale or corrupt")
            with self.assertRaisesRegex(ValueError, "digest changed"):
                smoke.compare(receipt, out, base, 0.3)
            base["frames"].pop()
            receipt.write_text(json.dumps(base))
            with self.assertRaisesRegex(ValueError, "one frame per surface"):
                smoke.compare(receipt, out, base, 0.3)


if __name__ == "__main__":
    unittest.main()
