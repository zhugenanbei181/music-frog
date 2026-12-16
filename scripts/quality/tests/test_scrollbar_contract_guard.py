"""Regression cases for the live NSH and Slint scrollbar policies."""
from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import unittest

QUALITY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(QUALITY))
SPEC = importlib.util.spec_from_file_location(
    "scrollbar_contract_guard", QUALITY / "scrollbar-contract-guard.py"
)
GUARD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GUARD)


class ScrollbarContract(unittest.TestCase):
    def setUp(self):
        self.contract = (GUARD.ROOT / GUARD.CONTRACT).read_text(encoding="utf-8")
        self.app = (GUARD.ROOT / GUARD.NSH / "lib.rs").read_text(encoding="utf-8")
        self.theme = (GUARD.ROOT / GUARD.NSH / "scrollbars.rs").read_text(encoding="utf-8")

    def test_real_surfaces_have_no_source_violations(self):
        self.assertEqual(GUARD.check(), [])

    def test_plain_literals_and_test_only_mentions_are_not_theme_wiring(self):
        bad = self.app.replace("effect(scrollbars::install);", "")
        bad += '\n// effect(scrollbars::install);\nconst TEXT: &str = "effect(scrollbars::install)";'
        self.assertTrue(GUARD.native_problems(self.contract, bad, self.theme))

    def test_inlined_geometry_or_always_visible_rail_is_rejected(self):
        for token, value in (
            ("metrics.thumb_margin_px", "2.0"),
            ("metrics.content_gutter_px", "16.0"),
            ("metrics.active_opacity", "0.4"),
            ("ScrollbarMode::Hover", "ScrollbarMode::Always"),
        ):
            with self.subTest(token=token):
                self.assertTrue(GUARD.native_problems(
                    self.contract, self.app, self.theme.replace(token, value)))

    def test_only_direct_axis_policies_count_for_each_slint_view(self):
        code = """
            // ScrollView { }
            ScrollView {
                text: "ScrollView { }";
                ScrollView {
                    horizontal-scrollbar-policy: ScrollBarPolicy.always-off;
                    vertical-scrollbar-policy: LumenTheme.compact-layout
                        ? ScrollBarPolicy.always-off : ScrollBarPolicy.as-needed;
                }
            }
        """
        views = list(GUARD.bodies(code))
        self.assertEqual(len(views), 2)
        self.assertTrue(GUARD.slint_problems(views[0][1]))
        self.assertFalse(GUARD.slint_problems(views[1][1]))
        self.assertTrue(GUARD.slint_problems(views[1][1].replace("as-needed", "always-on")))


if __name__ == "__main__":
    unittest.main()
