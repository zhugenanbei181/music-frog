#!/usr/bin/env python3
"""Positive and negative contract tests for the NSH surface-ladder guard.

The guard's own `--self-test` proves each rule on one planted palette. This
file proves the same rules from the outside: it loads the guard by path and
feeds it whole synthetic sources, pinning both sides of every boundary.

The published fact under test: one surface ladder per skin, read from its
single owner (`design_tokens.rs`), climbing monotonically in the skin's own
polarity, with no state that resolves to the surface it sits on and no second
palette in the NSH tree.
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import unittest


QUALITY = pathlib.Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "nsh_surface_ladder_guard",
    QUALITY / "nsh-surface-ladder-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)

TOKENS = GUARD.TOKENS.read_text(encoding="utf-8")
MODULES = GUARD.nsh_modules()


def findings(tokens: str = TOKENS, modules: dict | None = None, accepted: dict | None = None):
    return GUARD.violations(
        tokens,
        MODULES if modules is None else modules,
        accepted,
    )


class NshSurfaceLadderGuardTests(unittest.TestCase):
    def test_the_real_tree_is_clean(self) -> None:
        self.assertEqual(GUARD.live_violations(), [])

    def test_every_skin_is_read_from_the_owner(self) -> None:
        """The parser follows the source, so a new skin is checked, not missed."""
        cores = GUARD.core_palette(TOKENS)
        interactions = GUARD.interaction_palette(TOKENS)
        self.assertIn("Dark", cores)
        self.assertIn("Light", cores)
        self.assertIn("Forest", cores)
        self.assertIn("Amoled", cores)
        self.assertEqual(set(cores), set(interactions))

    def test_the_dark_ladder_climbs(self) -> None:
        cores = GUARD.core_palette(TOKENS)
        ladder = [GUARD.luminance(cores["Dark"][name]) for name in ("canvas", "sidebar", "card")]
        self.assertEqual(ladder, sorted(ladder))
        self.assertEqual(len(set(ladder)), 3)

    def test_a_sunken_card_is_caught(self) -> None:
        planted = TOKENS.replace(
            "card: RgbaToken::rgb(0.115, 0.130, 0.150),",
            "card: RgbaToken::rgb(0.030, 0.030, 0.030),",
            1,
        )
        self.assertNotEqual(planted, TOKENS)
        self.assertTrue(any("monotonically" in item for item in findings(planted)))

    def test_a_light_ladder_is_read_descending_when_it_descends(self) -> None:
        descending = (
            "pub const fn skin_core(skin: ThemeSkin) -> SkinCorePalette {\n"
            "    match skin {\n"
            "        ThemeSkin::Light => SkinCorePalette {\n"
            "            canvas: RgbaToken::rgb(1.0, 1.0, 1.0),\n"
            "            sidebar: RgbaToken::rgb(0.8, 0.8, 0.8),\n"
            "            card: RgbaToken::rgb(0.5, 0.5, 0.5),\n"
            "            card_border: RgbaToken::rgba(0.0, 0.0, 0.0, 0.1),\n"
            "            control_bg: RgbaToken::rgba(0.0, 0.0, 0.0, 0.2),\n"
            "        },\n"
            "    }\n"
            "}\n"
        )
        self.assertEqual(GUARD.ladder_findings(GUARD.core_palette(descending)), [])

    def test_a_control_that_is_the_card_again_is_caught(self) -> None:
        planted = TOKENS.replace(
            "control_bg: RgbaToken::rgba(1.0, 1.0, 1.0, 0.07),",
            "control_bg: RgbaToken::rgba(1.0, 1.0, 1.0, 0.0),",
            1,
        )
        self.assertTrue(any("reads as the card" in item for item in findings(planted)))

    def test_a_hover_that_is_the_card_again_is_caught(self) -> None:
        planted = TOKENS.replace(
            "hover: RgbaToken::rgba(1.0, 1.0, 1.0, 0.08),",
            "hover: RgbaToken::rgba(1.0, 1.0, 1.0, 0.0),",
            1,
        )
        self.assertTrue(any("hover wash reads as the card" in item for item in findings(planted)))

    def test_a_pressed_that_reads_as_hover_is_caught(self) -> None:
        planted = TOKENS.replace(
            "pressed: RgbaToken::rgba(1.0, 1.0, 1.0, 0.14),",
            "pressed: RgbaToken::rgba(1.0, 1.0, 1.0, 0.08),",
            1,
        )
        self.assertTrue(any("pressed wash reads as its hover" in item for item in findings(planted)))

    def test_a_second_palette_in_the_theme_primitives_is_caught(self) -> None:
        planted = dict(MODULES)
        planted[GUARD.UI] = (
            planted[GUARD.UI] + "\nfn private_ground() -> Color {\n    Color::rgb(0.1, 0.2, 0.3)\n}\n"
        )
        self.assertTrue(any("colour literal" in item for item in findings(modules=planted)))

    def test_a_page_hardcoding_a_colour_is_caught(self) -> None:
        planted = dict(MODULES)
        planted[GUARD.NSH / "pages/planted.rs"] = (
            'fn veil() -> Color {\n    Color::rgba(0, 0, 0, 128)\n}\n'
            'fn brand() -> &\'static str {\n    "#123456"\n}\n'
        )
        literals = [item for item in findings(modules=planted) if "colour literal" in item]
        self.assertEqual(len(literals), 2, literals)

    def test_a_token_conversion_is_not_a_second_palette(self) -> None:
        planted = dict(MODULES)
        planted[GUARD.NSH / "pages/planted.rs"] = (
            "fn convert(value: RgbaToken) -> Rgba {\n"
            "    Rgba { r: value.r, g: value.g, b: value.b, a: value.a }\n"
            "}\n"
            "fn clear_marker() -> Rgba {\n"
            "    Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }\n"
            "}\n"
        )
        self.assertEqual(findings(modules=planted), [])

    def test_the_inventory_covers_every_live_finding(self) -> None:
        live = GUARD.all_findings(TOKENS, MODULES)
        self.assertEqual(GUARD.covered(live, GUARD.ACCEPTED_LADDER), [])
        self.assertEqual(
            sum(count for count, _reason in GUARD.ACCEPTED_LADDER.values()),
            len(live),
        )

    def test_a_repaid_entry_is_reported(self) -> None:
        notices = GUARD.stale_inventory([], {("ladder", "Forest"): (1, "repaid")})
        self.assertTrue(any("ACCEPTED_LADDER" in notice for notice in notices), notices)


if __name__ == "__main__":
    unittest.main()
