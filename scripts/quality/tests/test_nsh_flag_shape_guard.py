#!/usr/bin/env python3
"""Positive and negative contract tests for the NSH flag-shape guard.

The guard's own `--self-test` proves each rule on one planted flag. This file
proves the same rules from the outside: it loads the guard by path and feeds
it whole synthetic sources, pinning both the rule and the boundary of every
exemption.

The published fact under test: a national flag is a 4:3 full-bleed rectangle
with square corners, and its family is one inventory shared by the catalogue,
the assets on disk and the Rust matcher.
"""

from __future__ import annotations

import importlib.util
import json
import pathlib
import sys
import unittest


QUALITY = pathlib.Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "nsh_flag_shape_guard",
    QUALITY / "nsh-flag-shape-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)

WIDGETS = GUARD.WIDGETS.read_text(encoding="utf-8")
SITES = GUARD.nsh_call_sites()
CATALOGUE = json.loads(GUARD.CATALOGUE.read_text(encoding="utf-8"))
ASSETS = GUARD.flag_assets()
RUST = GUARD.COUNTRY_FLAGS.read_text(encoding="utf-8")


def findings(
    widgets: str = WIDGETS,
    call_sites: dict | None = None,
    catalogue: dict | None = None,
    assets: dict | None = None,
    rust: str = RUST,
):
    return GUARD.violations(
        widgets,
        SITES if call_sites is None else call_sites,
        CATALOGUE if catalogue is None else catalogue,
        ASSETS if assets is None else assets,
        rust,
    )


class NshFlagShapeGuardTests(unittest.TestCase):
    def test_the_real_tree_is_clean(self) -> None:
        self.assertEqual(GUARD.live_violations(), [])

    def test_the_family_is_the_catalogue(self) -> None:
        codes = GUARD.catalogue_codes(CATALOGUE)
        self.assertEqual(len(codes), len(ASSETS))
        self.assertEqual(set(codes), set(ASSETS))

    def test_the_plate_ratio_is_read_from_the_source(self) -> None:
        match = GUARD.PLATE_HEIGHT.search(WIDGETS)
        self.assertIsNotNone(match)
        ratio = GUARD.RATIO.search(match.group(1))
        self.assertIsNotNone(ratio)
        self.assertAlmostEqual(float(ratio.group(1)) / float(ratio.group(2)), 3 / 4)

    def test_a_square_plate_is_caught(self) -> None:
        planted = WIDGETS.replace("side * 3.0 / 4.0", "side * 1.0 / 1.0", 1)
        self.assertTrue(any("4:3" in item for item in findings(widgets=planted)))

    def test_a_rounded_container_around_a_flag_is_caught(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    view().rounded(px(999.0)).child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        found = findings(call_sites={GUARD.ROOT / "planted.rs": text})
        self.assertTrue(any("declares a corner" in item for item in found), found)

    def test_a_rounded_sibling_is_not_the_flags_container(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    view().child(\n"
            "        button().rounded(px(999.0)).child(text(\"x\")),\n"
            "    ).child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        self.assertEqual(findings(call_sites={GUARD.ROOT / "planted.rs": text}), [])

    def test_a_comment_mentioning_a_corner_does_not_count(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    // never .rounded(px(999.0)) around flag_plate\n"
            "    view().child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        self.assertEqual(findings(call_sites={GUARD.ROOT / "planted.rs": text}), [])

    def test_a_missing_asset_is_caught(self) -> None:
        planted = dict(ASSETS)
        planted.pop("HK")
        self.assertTrue(any("missing" in item for item in findings(assets=planted)))

    def test_an_uncatalogued_asset_is_caught(self) -> None:
        planted = dict(ASSETS)
        planted["ZZ"] = "zz.svg"
        self.assertTrue(any("uncatalogued" in item for item in findings(assets=planted)))

    def test_an_embedded_code_the_catalogue_lacks_is_caught(self) -> None:
        planted = RUST.replace(
            '"HK" => include_bytes!("../assets/flags/hk.svg"),',
            '"HK" => include_bytes!("../assets/flags/hk.svg"),\n        '
            '"ZZ" => include_bytes!("../assets/flags/zz.svg"),',
            1,
        )
        self.assertNotEqual(planted, RUST)
        self.assertTrue(
            any("does not register flag.ZZ" in item for item in findings(rust=planted))
        )

    def test_a_code_painting_another_country_is_caught(self) -> None:
        planted = RUST.replace(
            '"HK" => include_bytes!("../assets/flags/hk.svg"),',
            '"HK" => include_bytes!("../assets/flags/cn.svg"),',
            1,
        )
        self.assertTrue(
            any("may not paint another country" in item for item in findings(rust=planted))
        )


if __name__ == "__main__":
    unittest.main()
