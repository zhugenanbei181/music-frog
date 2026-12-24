"""Mutation checks for the NSH list-page guard.

The guard's own self-test proves it bites on the live tree. These checks
prove the same rules from the outside: they copy the shell's source into a
temporary tree, plant a page that breaks one rule each, and read the
guard's findings back. A guard that only bites in its own process would pass
its own self-test and still let a broken page ship.
"""

import importlib.util
import pathlib
import shutil
import sys
import tempfile
import unittest


QUALITY = pathlib.Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "nsh_list_page_guard",
    QUALITY / "nsh-list-page-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)


class NshListPageGuardPlantTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.temporary.name)
        self.nsh = self.root / "src"
        shutil.copytree(GUARD.NSH, self.nsh)

    def tearDown(self):
        self.temporary.cleanup()

    def findings(self):
        return GUARD.violations(self.nsh)

    def plant(self, relative, old, new):
        target = self.nsh / relative
        text = target.read_text(encoding="utf-8")
        self.assertIn(old, text, f"{relative} no longer holds the planted shape")
        target.write_text(text.replace(old, new, 1), encoding="utf-8")

    def test_the_real_tree_is_clean(self):
        self.assertEqual(GUARD.violations(), [])

    def test_a_copied_tree_is_clean(self):
        self.assertEqual(self.findings(), [])

    def test_a_content_card_is_caught(self):
        self.plant(
            "pages/logs.rs",
            "list_card(CardHeight::PageBody)",
            "list_card(CardHeight::Content)",
        )
        self.assertTrue(any("content height mode" in item for item in self.findings()))

    def test_a_bare_scroll_is_caught(self):
        self.plant(
            "pages/rules.rs",
            "page_body_frame()",
            "page_body_frame().child(scroll())",
        )
        self.assertTrue(any("bare scroll" in item for item in self.findings()))

    def test_a_viewport_outside_the_shared_list_body_is_caught(self):
        self.plant(
            "pages/connections.rs",
            'list_body("connections-viewport")',
            'view().test_id("connections-viewport")',
        )
        self.assertTrue(
            any("no longer mounts the shared list body" in item for item in self.findings())
        )

    def test_a_page_that_measures_the_window_is_caught(self):
        self.plant(
            "pages/connections.rs",
            "page_body_frame().child(",
            "page_body_frame().h(window().height.0).child(",
        )
        self.assertTrue(any("reads the window" in item for item in self.findings()))

    def test_a_page_that_measures_its_own_layout_height_is_caught(self):
        self.plant(
            "pages/rules.rs",
            "page_body_frame()",
            "page_body_frame()\n            .on_layout(|bounds: &Bounds<Points>| { let _ = bounds.size.height; })",
        )
        self.assertTrue(any("measures a layout height" in item for item in self.findings()))

    def test_a_page_outside_the_shared_page_body_is_caught(self):
        self.plant("pages/logs.rs", "page_body_frame()", "view().flex_1()")
        self.assertTrue(
            any("does not paint in the shared page body" in item for item in self.findings())
        )

    def test_a_fourth_page_cannot_grow_its_own_list_body(self):
        self.plant(
            "pages/dns.rs",
            "use crate::store;",
            "use crate::store;\n\nfn list_body(id: &str) -> impl IntoElement { scroll().test_id(id) }\n",
        )
        self.assertTrue(any("second copy of the list body" in item for item in self.findings()))

    def test_a_fourth_page_cannot_grow_its_own_card_mode(self):
        self.plant(
            "pages/dns.rs",
            "use crate::store;",
            "use crate::store;\n\nenum CardHeight { Content, PageBody }\n",
        )
        self.assertTrue(
            any("second copy of the card height mode" in item for item in self.findings())
        )

    def test_a_second_page_body_height_publisher_is_caught(self):
        self.plant(
            "pages/rules.rs",
            "use crate::store;",
            "use crate::store;\n\nfn height() { global::<PageBodyHeight>().set(PageBodyHeight(1.0)); }\n",
        )
        self.assertTrue(
            any(
                "second copy of the page body height publication" in item
                for item in self.findings()
            )
        )

    def test_an_owner_that_drops_a_fact_is_caught(self):
        self.plant(
            "components/page_body.rs",
            "pub(crate) fn list_body",
            "pub(crate) fn list_body_again",
        )
        self.assertTrue(any("is declared 0 times" in item for item in self.findings()))

    def test_a_missing_owner_is_caught(self):
        (self.nsh / "components/page_body.rs").unlink()
        self.assertTrue(any("the shared page body owner is missing" in item for item in self.findings()))


if __name__ == "__main__":
    unittest.main()
