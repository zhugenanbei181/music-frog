"""Regression cases for the NSH numeric-role guard.

The guard protects one published fact: a numeric readout asks for a numeric
`TextRole` - the contract's monospaced family - instead of a hand-picked size
plus a manual `.tabular_nums()`, so same-role values share a baseline.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import unittest

QUALITY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(QUALITY))
SPEC = importlib.util.spec_from_file_location(
    "nsh_numeric_role_guard", QUALITY / "nsh-numeric-role-guard.py"
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


class NshNumericRoleGuardTests(unittest.TestCase):
    def test_the_contract_publishes_a_numeric_family(self):
        """The role set already has numeric roles: no new identity is needed."""
        numeric = GUARD.numeric_roles()
        self.assertTrue({"NumericLarge", "NumericDense", "NumericSmall"} <= numeric, numeric)
        self.assertIn("Mono", numeric)
        self.assertNotIn("Micro", numeric)
        self.assertNotIn("BodyLarge", numeric)

    def test_real_surface_has_no_violation(self):
        self.assertEqual(GUARD.violations(), [])

    def test_a_numeric_role_is_accepted(self):
        block = (
            "text(value)"
            ".text_size(ui::role_size(TextRole::NumericDense))"
            ".tabular_nums()"
        )
        self.assertEqual(GUARD.size_findings(block, GUARD.numeric_roles()), [])

    def test_a_hand_picked_size_is_rejected(self):
        block = "text(value).text_size(px(13.0)).tabular_nums()"
        found = GUARD.size_findings(block, GUARD.numeric_roles())
        self.assertTrue(any("hand-picked size" in item for item in found), found)

    def test_a_default_size_is_rejected(self):
        block = "text(value).font_weight(FontWeight::SEMIBOLD).tabular_nums()"
        found = GUARD.size_findings(block, GUARD.numeric_roles())
        self.assertTrue(any("default size" in item for item in found), found)

    def test_a_proportional_role_is_rejected(self):
        """A proportional face has no tabular figures: the column still shifts."""
        block = "text(value).text_size(ui::role_size(TextRole::Micro)).tabular_nums()"
        found = GUARD.size_findings(block, GUARD.numeric_roles())
        self.assertTrue(any("not a numeric role" in item for item in found), found)

    def test_a_numeric_helper_with_a_proportional_role_is_rejected(self):
        source = (
            "fn row() {\n"
            "    ui_widgets::numeric_action_label(\n"
            "        IconSemantic::Activity,\n"
            "        TextRole::Micro,\n"
            "        || theme().muted_foreground,\n"
            "        move || latency.clone(),\n"
            "    );\n"
            "}\n"
        )
        found = GUARD.findings_in_source("planted.rs", source, GUARD.numeric_roles())
        self.assertTrue(
            any(
                "numeric_action_label passes TextRole::Micro" in detail
                for _file, _function, detail, _line in found
            ),
            found,
        )

    def test_a_numeric_helper_with_a_numeric_role_is_accepted(self):
        source = (
            "fn row() {\n"
            "    ui_widgets::numeric_action_label(\n"
            "        IconSemantic::Activity,\n"
            "        TextRole::NumericSmall,\n"
            "        || theme().muted_foreground,\n"
            "        move || latency.clone(),\n"
            "    );\n"
            "}\n"
        )
        self.assertEqual(
            GUARD.findings_in_source("planted.rs", source, GUARD.numeric_roles()), []
        )

    def test_a_new_page_cannot_repeat_the_hand_rolled_pattern(self):
        """A new source file with a hand-picked size is caught, not tolerated."""
        source = (
            "fn readout() {\n"
            "    text(value)\n"
            "        .text_size(px(13.0))\n"
            "        .tabular_nums()\n"
            "}\n"
        )
        found = GUARD.findings_in_source("crates/infiltrator-nsh/src/pages/new.rs", source, GUARD.numeric_roles())
        self.assertTrue(any("hand-picked size" in detail for _f, _fn, detail, _l in found), found)

    def test_the_acceptance_inventory_only_shrinks(self):
        """An accepted site that is gone must be deleted, not kept."""
        original = GUARD.findings
        GUARD.findings = lambda files=None, numeric=None: []
        try:
            notices = GUARD.stale_inventory()
        finally:
            GUARD.findings = original
        self.assertTrue(any("ACCEPTED_SITES" in notice for notice in notices), notices)


if __name__ == "__main__":
    unittest.main()
