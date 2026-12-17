from pathlib import Path
import tempfile
import unittest

from native_interaction_smoke import Word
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


if __name__ == "__main__":
    unittest.main()
