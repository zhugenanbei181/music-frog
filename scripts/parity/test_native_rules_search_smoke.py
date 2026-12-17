from pathlib import Path
import tempfile
import unittest

from PIL import Image

from native_interaction_smoke import Word
import native_rules_highlight_pixels as pixels
import native_rules_search_smoke as rules


def word(text, line, x, y):
    return Word(text, ("1", "1", str(line)), x, y, 20, 10)


class NativeSyntheticRulesTests(unittest.TestCase):
    def test_order_is_read_from_paint_not_from_fixture_or_ocr_order(self):
        words = [word("RULE-SET,willow-fixture,FORWARD,no-resolve", 3, 50, 350),
                 word("DOMAIN-SUFFIX,juniper.test,DIRECT", 1, 50, 250),
                 word("DOMAIN,redwood.test,REJECT", 2, 50, 300)]
        self.assertEqual(rules.row_order(words, 220), ("juniper", "redwood", "willow"))
        # Retaining a filter draft in a toolbar is not a visible data row.
        self.assertEqual(rules.row_order([word("willow", 1, 20, 110)], 220), ())
        # Even joined OCR lines must not silently re-order the rule markers.
        joined = [word("willow-fixture redwood.test", 1, 100, 270)]
        self.assertEqual(rules.row_order(joined, 220), ("willow", "redwood"))

    def test_rule_column_uses_the_measured_field_anchor_at_each_size(self):
        self.assertEqual(rules.rule_column((1180, 780), (265, 187, 451, 207)), (254, 218, 702, 772))
        self.assertEqual(rules.rule_column((720, 480), (89, 188, 275, 208)), (78, 219, 526, 472))

    def test_fixture_requires_a_recognizable_complete_owner_audit(self):
        with tempfile.TemporaryDirectory() as scratch:
            file = Path(scratch) / rules.AUDIT_NAME
            file.write_text(f"{rules.AUDIT_HEADER}\nread\nread\n")
            self.assertEqual(rules.audit_metrics(file), {"snapshot_reads": 2, "write_attempts_rejected": 0})
            file.write_text(f"{rules.AUDIT_HEADER}\nread\nwrite-rejected\n")
            self.assertEqual(rules.audit_metrics(file), {"snapshot_reads": 1, "write_attempts_rejected": 1})
            for body in ("wrong header\nread\n", f"{rules.AUDIT_HEADER}\nread\nwrite-"):
                file.write_text(body)
                with self.assertRaises(ValueError):
                    rules.audit_metrics(file)

    def test_success_requires_all_real_readbacks_and_zero_attempts(self):
        checks = [{"step": step, "status": "observed"} for step in sorted(rules.EXPECTED_CHECKS)]
        audit = {"snapshot_reads": 2, "write_attempts_rejected": 0}
        self.assertTrue(rules.cell_passed({"checks": checks, "synthetic_owner_audit": audit}))
        self.assertFalse(rules.cell_passed({"checks": checks[:-1], "synthetic_owner_audit": audit}))
        self.assertFalse(rules.cell_passed({"checks": checks}))
        self.assertFalse(rules.cell_passed({"checks": checks, "synthetic_owner_audit": {
            "snapshot_reads": 2, "write_attempts_rejected": 1,
        }}))


class MatchingPixelsTests(unittest.TestCase):
    bg = (36, 36, 36)
    unfiltered_ink = (240, 246, 252)
    fill = (114, 189, 244)
    ink = (8, 8, 8)

    def setUp(self):
        self.boxes = [(12 + 8 * index, 80, 18 + 8 * index, 92)
                      for index in range(len(pixels.EXPRESSION))]
        self.base = Image.new("RGB", (404, 150), self.bg)
        for x0, y0, x1, y1 in self.boxes:
            # High-contrast strokes with an asymmetric interior and blank
            # spacing. Positive and negative tests share the same glyph mask.
            self.base.paste(self.unfiltered_ink, (x0 + 1, y0 + 3, x0 + 3, y1 - 1))
            self.base.paste(self.unfiltered_ink, (x0 + 3, y0 + 4, x1 - 1, y0 + 6))
        self.ref = pixels.reference(self.base, self.boxes)
        self.matched = Image.new("RGB", self.base.size, self.bg)
        self.matched.paste(self.base.crop((0, 68, self.base.width, 104)), (0, 31))
        self.active_box = pixels.moved(self.ref.target, 0, -37)

    def wash(self, box, draw_ink=True):
        for y in range(box[1], box[3]):
            for x in range(box[0], box[2]):
                color = self.matched.getpixel((x, y))
                value = self.ink if draw_ink and color == self.unfiltered_ink else self.fill
                self.matched.putpixel((x, y), value)

    def test_exact_fragment_with_original_ink_and_clean_clear(self):
        self.wash(self.active_box)
        observed = pixels.highlighted(self.matched, self.ref, 20)
        self.assertEqual(observed["target_box"], self.active_box)
        self.assertGreater(observed["ink_fill_contrast"], 4.5)
        self.assertEqual(observed["glyph_overlap"], 1.0)
        self.assertTrue(observed["unmatched_neighbours_identical"])
        self.assertTrue(pixels.restored(self.base, self.ref, 20)["unmarked_pixels_restored"])
        with self.assertRaisesRegex(pixels.Unproven, "did not restore"):
            pixels.restored(self.matched, self.ref, 20)

    def test_unstyled_wrong_fragment_bleed_and_solid_patch_do_not_pass(self):
        with self.assertRaisesRegex(pixels.Unproven, "no distinct painted fill"):
            pixels.highlighted(self.matched, self.ref, 20)
        wrong = (344, self.active_box[1], 384, self.active_box[3])
        self.wash(wrong)
        with self.assertRaisesRegex(pixels.Unproven, "no distinct painted fill"):
            pixels.highlighted(self.matched, self.ref, 20)
        self.wash(self.active_box, draw_ink=False)
        with self.assertRaisesRegex(pixels.Unproven, "legible native ink"):
            pixels.highlighted(self.matched, self.ref, 20)
        self.wash(pixels.moved(self.ref.anchors[0], 0, -37))
        with self.assertRaisesRegex(pixels.Unproven, "could not be uniquely aligned"):
            pixels.highlighted(self.matched, self.ref, 20)

    def test_margin_fill_or_exact_duplicate_anchor_cannot_establish_identity(self):
        overflow = (self.active_box[0], self.active_box[1], self.active_box[2] + 8, self.active_box[3])
        self.wash(overflow)
        with self.assertRaisesRegex(pixels.Unproven, "not confined"):
            pixels.highlighted(self.matched, self.ref, 20)
        self.matched.paste(self.base.crop((0, 68, self.base.width, 104)), (0, 59))
        with self.assertRaisesRegex(pixels.Unproven, r"\(2 matches\)"):
            pixels.highlighted(self.matched, self.ref, 20)

    def test_two_independent_decoy_marks_must_disappear(self):
        decoys = ((30, 32, 90, 40), (30, 56, 90, 64))
        for left, top, right, bottom in decoys:
            self.base.paste(self.unfiltered_ink, (left + 3, top + 1, right - 3, bottom - 3))
        ref = pixels.reference(self.base, self.boxes, decoys)
        pixels.narrowed(self.matched, ref, 20)
        left, top, _, _ = decoys[1]
        self.matched.paste(self.base.crop(decoys[1]), (left, top + 6))
        with self.assertRaisesRegex(pixels.Unproven, "nonmatching painted rules"):
            pixels.narrowed(self.matched, ref, 20)

    def test_match_pixel_steps_required_separately_from_ordinary_filtering(self):
        audit = {"snapshot_reads": 2, "write_attempts_rejected": 0}
        checks = [{"step": step, "status": "observed"} for step in sorted(rules.EXPECTED_CHECKS)]
        result = {"checks": checks, "synthetic_owner_audit": audit}
        self.assertTrue(rules.cell_passed(result))
        self.assertFalse(rules.cell_passed(result, check_highlight=True))
        checks.extend({"step": step, "status": "observed"}
                      for step in sorted(rules.HIGHLIGHT_CHECKS - rules.EXPECTED_CHECKS))
        self.assertTrue(rules.cell_passed(result, check_highlight=True))
        checks[-1]["status"] = "not-observed"
        self.assertFalse(rules.cell_passed(result, check_highlight=True))

    def test_box_requires_complete_original_visible_expression(self):
        # The OCR witness starts in a crop and uses a bottom-origin y axis.
        output = "\n".join(f"{char} {8 * i} 12 {8 * i + 6} 24 0"
                           for i, char in enumerate(pixels.EXPRESSION))
        boxes = pixels.glyph_boxes(output, (10, 20, 400, 70), 2)
        first = pixels.EXPRESSION.index(pixels.FRAGMENT)
        self.assertEqual(pixels.span(boxes, pixels.FRAGMENT)[0], 10 + first * 4)
        self.assertEqual(boxes[0], (10, 58, 13, 64))
        with self.assertRaisesRegex(pixels.Unproven, "complete original"):
            pixels.glyph_boxes(output[output.find("\n") + 1:], (10, 20, 400, 70), 2)


if __name__ == "__main__":
    unittest.main()
