import unittest

from native_interaction_smoke import Word
import native_nsh_navigation_smoke as navigation


def word(text, line, x, y, width=25):
    return Word(text, ("1", "1", str(line)), x, y, width, 12)


def words(phrase, line, x, y):
    return [word(part, line, x + i * 40, y) for i, part in enumerate(phrase.split())]


class NativeNshNavigationTests(unittest.TestCase):
    def test_modal_crop_uses_the_navigation_layout_at_both_sizes(self):
        self.assertEqual(navigation.dialog_box((1180, 780)), (325, 176, 855, 604))
        self.assertEqual(navigation.dialog_box((720, 480)), (95, 26, 625, 454))
        self.assertEqual(navigation.dialog_box((180, 200)), (0, 0, 180, 200))

    def test_query_anchor_comes_from_the_actual_modal_not_the_dimmer_toolbar(self):
        toolbar = words("Search pages", 1, 50, 42)
        compact = words("Page navigation", 2, 127, 63)
        standard = words("Page navigation", 3, 357, 213)
        self.assertEqual(navigation.query_bounds(toolbar + compact, (720, 480)), (135, 97, 359, 120))
        self.assertEqual(navigation.query_bounds(toolbar + standard, (1180, 780)), (365, 247, 589, 270))
        self.assertIsNone(navigation.query_bounds(toolbar, (720, 480)))
        self.assertIsNone(navigation.query_bounds(compact + standard, (720, 480)))
        self.assertIsNone(navigation.query_bounds(compact, (220, 120)))

    def test_toolbar_calibration_does_not_take_the_same_prompt_inside_the_body(self):
        toolbar = words("Search pages", 1, 104, 20)
        prompt = words("Search pages", 2, 139, 102)
        self.assertEqual(navigation.toolbar_bounds(toolbar + prompt), (101, 16, 172, 37))
        self.assertIsNone(navigation.toolbar_bounds(prompt))
        self.assertIsNone(navigation.toolbar_bounds(toolbar + words("Search pages", 3, 280, 20)))

    def test_query_text_cannot_pass_as_a_painted_local_result(self):
        box = (134, 97, 358, 118)
        query = words("Go to Logs", 1, 138, 101)
        row = words("Go to Logs", 2, 138, 140)
        self.assertIsNone(navigation.result_point(query, box, "Go to Logs"))
        self.assertEqual(navigation.result_point(query + row, box, "Go to Logs"), (190, 146))
        self.assertIsNone(navigation.result_point(query + row + words("Go to Logs", 3, 138, 165),
                                                  box, "Go to Logs"))

    def test_filtered_row_needs_exact_painted_input_and_disappearance_of_old_row(self):
        box = (135, 97, 359, 120)
        paint = words("Go to Logs", 1, 138, 140)
        self.assertEqual(navigation.filtered_result((paint, box, "Go to Logs"), "Go to Logs"), (190, 146))
        self.assertIsNone(navigation.filtered_result((paint, box, "Go to"), "Go to Logs"))
        unfiltered = paint + words("Go to Profiles", 2, 138, 170)
        self.assertIsNone(navigation.filtered_result((unfiltered, box, "Go to Logs"), "Go to Logs"))
        duplicate = unfiltered + words("Go to Profiles", 3, 138, 200)
        self.assertIsNone(navigation.filtered_result((duplicate, box, "Go to Logs"), "Go to Logs"))

    def test_the_colored_rules_tab_has_a_separate_crop_from_the_search_input(self):
        self.assertEqual(navigation.rules_tab_box((89, 187, 275, 207)), (89, 111, 159, 133))
        self.assertEqual(navigation.rules_tab_box((265, 187, 451, 207)), (265, 111, 335, 133))

    def test_willow_neighbours_identify_one_real_rule_independent_of_the_input(self):
        top = 207
        row = words("RULE-SET, FORWARD,no-resolve", 2, 93, 412)
        prompt = words("willow", 1, 93, 195)
        self.assertEqual(navigation.willow_row(prompt + row, top), "rule set forward no resolve")
        self.assertIsNone(navigation.willow_row(prompt, top))
        self.assertIsNone(navigation.willow_row(row + words("DOMAIN-SUFFIX, DIRECT", 3, 93, 440), top))
        self.assertIsNone(navigation.willow_row(row + words("redwood.test REJECT", 3, 93, 440), top))
        self.assertIsNone(navigation.willow_row(row + words("RULE-SET, FORWARD,no-resolve", 3, 93, 440), top))
        self.assertIsNone(navigation.willow_row(words("RULE-SET FORWARD", 1, 93, 412), top))

    def cell(self, viewport):
        return {
            "viewport": viewport,
            "geometry": navigation.native.VIEWPORTS[viewport],
            "checks": [{"step": step, "status": "observed", "frame_sha256": "a" * 64}
                       for step in sorted(navigation.NEEDED)],
            "synthetic_owner_audit": {"snapshot_reads": 3, "write_attempts_rejected": 0},
        }

    def test_a_receipt_requires_distinct_viewports_and_the_entire_observed_path(self):
        standard, compact = self.cell("standard"), self.cell("compact")
        self.assertTrue(navigation.passed_both([standard, compact]))
        self.assertFalse(navigation.passed_both([standard]))
        self.assertFalse(navigation.passed_both([standard, standard]))
        self.assertFalse(navigation.cell_passed({**compact, "geometry": (1180, 780)}))
        self.assertFalse(navigation.cell_passed({**compact, "checks": compact["checks"][:-1]}))
        self.assertFalse(navigation.cell_passed({**compact, "checks": compact["checks"][:-1]
                                                + [compact["checks"][0]]}))
        first = standard["checks"][0]
        first["status"] = "not-observed"
        self.assertFalse(navigation.passed_both([standard, compact]))
        first["status"] = "observed"
        for no_digest in ("", None):
            first["frame_sha256"] = no_digest
            self.assertFalse(navigation.passed_both([standard, compact]))

    def test_owner_has_to_be_read_and_never_attempted_a_write(self):
        cell = self.cell("compact")
        self.assertTrue(navigation.cell_passed(cell))
        del cell["synthetic_owner_audit"]
        self.assertFalse(navigation.cell_passed(cell))
        for audit in ((3, 1), (0, 0)):
            cell["synthetic_owner_audit"] = dict(zip(("snapshot_reads", "write_attempts_rejected"), audit))
            self.assertFalse(navigation.cell_passed(cell))


if __name__ == "__main__":
    unittest.main()
