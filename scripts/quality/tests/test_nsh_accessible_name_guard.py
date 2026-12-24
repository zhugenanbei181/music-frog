"""Regression cases for the NSH accessible-name guard.

The guard protects one published fact: within one frame (the shell chrome plus
one page), an action is addressable - no two different actions may resolve to
the same accessible name, and a glyph-only control must still carry a name.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys
import unittest

QUALITY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(QUALITY))
SPEC = importlib.util.spec_from_file_location(
    "nsh_accessible_name_guard", QUALITY / "nsh-accessible-name-guard.py"
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


def site(
    file: str,
    line: int,
    keys: set[str],
    *,
    glyph: bool = False,
    text: bool = True,
    test_id: str | None = None,
    function: str = "planted",
    named: bool = False,
) -> dict[str, object]:
    """One control the guard reads, as `control_sites` publishes it."""
    return {
        "file": file,
        "line": line,
        "function": function,
        "test_id": test_id,
        "keys": set(keys),
        "glyph": glyph,
        "text": text,
        "named": named,
    }


class NshAccessibleNameGuardTests(unittest.TestCase):
    def test_real_surface_has_no_violation(self):
        self.assertEqual(GUARD.violations(), [])

    def test_the_retired_sidebar_words_are_gone_from_both_tables(self):
        tables = GUARD.locale_tables()
        for language, table in tables.items():
            with self.subTest(language=language):
                self.assertNotIn("nav_sidebar_toggle_collapse", table)
                self.assertNotIn("nav_sidebar_toggle_expand", table)

    def test_the_sidebar_owns_a_dialect_of_its_own(self):
        tables = GUARD.locale_tables()
        self.assertEqual(tables["en-US"]["nav_sidebar_hide"], "Hide navigation")
        self.assertEqual(tables["en-US"]["nav_sidebar_show"], "Show navigation")
        self.assertEqual(tables["zh-CN"]["nav_sidebar_hide"], "隐藏导航")
        self.assertEqual(tables["zh-CN"]["nav_sidebar_show"], "显示导航")

    def test_the_old_collapse_collision_is_rejected(self):
        """The measured defect: chrome toggle and content disclosure, one word."""
        tables = {
            "zh-CN": {"rules_collapse": "折叠", "nav_sidebar_toggle_collapse": "收起"},
            "en-US": {"rules_collapse": "Collapse", "nav_sidebar_toggle_collapse": "Collapse"},
        }
        sites = [
            site(
                "crates/infiltrator-nsh/src/components/sidebar.rs",
                60,
                {"nav_sidebar_toggle_collapse"},
                glyph=True,
                test_id="shell-sidebar-toggle",
            ),
            site(
                "crates/infiltrator-nsh/src/pages/proxies_row_actions.rs",
                60,
                {"rules_collapse"},
                function="group_toggle_button",
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            found = GUARD.violations(frames=[("planted", [])], tables=tables)
        finally:
            GUARD.control_sites = original
        self.assertTrue(
            any("names 2 different actions" in item and "'Collapse'" in item for item in found),
            found,
        )

    def test_the_shipped_sidebar_words_do_not_collide(self):
        """The fix: the chrome names the column it moves."""
        tables = {
            "zh-CN": {"rules_collapse": "折叠", "nav_sidebar_hide": "隐藏导航"},
            "en-US": {"rules_collapse": "Collapse", "nav_sidebar_hide": "Hide navigation"},
        }
        sites = [
            site(
                "crates/infiltrator-nsh/src/components/sidebar.rs",
                60,
                {"nav_sidebar_hide"},
                glyph=True,
                test_id="shell-sidebar-toggle",
            ),
            site(
                "crates/infiltrator-nsh/src/pages/proxies_row_actions.rs",
                60,
                {"rules_collapse"},
                function="group_toggle_button",
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            found = GUARD.violations(frames=[("planted", [])], tables=tables)
        finally:
            GUARD.control_sites = original
        self.assertEqual(found, [])

    def test_one_action_rendered_twice_is_not_a_collision(self):
        """Per-row toggles read one key: one action, repeated on purpose."""
        sites = [
            site(
                "crates/infiltrator-nsh/src/pages/proxies_row_actions.rs",
                60,
                {"rules_expand"},
                function="group_toggle_button",
            ),
            site(
                "crates/infiltrator-nsh/src/pages/proxies_row_actions.rs",
                90,
                {"rules_expand"},
                function="detail_toggle_button",
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            self.assertEqual(GUARD.violations(frames=[("planted", [])]), [])
        finally:
            GUARD.control_sites = original

    def test_a_glyph_only_control_without_a_name_is_rejected(self):
        sites = [
            site(
                "crates/infiltrator-nsh/src/pages/traffic.rs",
                399,
                set(),
                glyph=True,
                text=False,
                test_id="traffic-clear",
                function="clear",
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            found = GUARD.violations(frames=[("planted", [])])
        finally:
            GUARD.control_sites = original
        self.assertTrue(any("publishes no accessible name" in item for item in found), found)

    def test_a_named_glyph_only_control_is_accepted(self):
        sites = [
            site(
                "crates/infiltrator-nsh/src/pages/traffic.rs",
                399,
                {"common_clear"},
                glyph=True,
                text=False,
                test_id="traffic-clear",
                function="clear",
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            self.assertEqual(GUARD.violations(frames=[("planted", [])]), [])
        finally:
            GUARD.control_sites = original

    def test_a_glyph_only_control_with_an_explicit_label_is_accepted(self):
        """An `accessibility_label` names the control even without a locale key."""
        sites = [
            site(
                "crates/infiltrator-nsh/src/pages/traffic.rs",
                399,
                set(),
                glyph=True,
                text=False,
                test_id="traffic-clear",
                function="clear",
                named=True,
            ),
        ]
        original = GUARD.control_sites
        GUARD.control_sites = lambda files, helpers: sites
        try:
            self.assertEqual(GUARD.violations(frames=[("planted", [])]), [])
        finally:
            GUARD.control_sites = original

    def test_the_acceptance_inventory_only_shrinks(self):
        """An accepted collision that is gone must be deleted, not kept."""
        original = GUARD.accepted_name_entries
        GUARD.accepted_name_entries = lambda: set()
        try:
            notices = GUARD.stale_inventory()
        finally:
            GUARD.accepted_name_entries = original
        self.assertTrue(any("ACCEPTED_SHARED_NAMES" in notice for notice in notices), notices)


if __name__ == "__main__":
    unittest.main()
