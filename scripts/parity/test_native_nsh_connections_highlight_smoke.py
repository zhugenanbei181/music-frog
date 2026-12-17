import tempfile
import unittest
from pathlib import Path

from native_interaction_smoke import Word
import native_nsh_connections_highlight_smoke as probe


def words(text, line, top=160):
    return [Word(token, ("1", "1", str(line)), 26 + index * 32, top, 25, 12)
            for index, token in enumerate(text.split())]


class ConnectionsNativeReceiptTests(unittest.TestCase):
    def test_audit_counts_actual_reads_and_rejected_writes(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "fixture.audit"
            path.write_bytes(probe.AUDIT_HEADER + b"read\nread\nwrite-rejected\n")
            self.assertEqual(probe.audit_metrics(path), {"snapshot_reads": 2, "write_attempts_rejected": 1})
            for body in (b"wrong-header\nread\n", probe.AUDIT_HEADER + b"read", probe.AUDIT_HEADER + b"maybe\n"):
                path.write_bytes(body)
                with self.assertRaises(ValueError):
                    probe.audit_metrics(path)

    def test_literal_headline_requires_one_painted_result_below_the_chrome(self):
        only_input = words("eST.FiXTUrE.TeST:8443", 1, 160)
        chrome = words("west.fixture.test:8443", 2, 42)
        target = words("west.fixture.test:8443 privacy-probe", 3, 330)
        self.assertEqual(probe.literal_line(only_input + chrome + target, probe.TARGET), (26, 330, 83, 342))
        with self.assertRaises(probe.pixels.Unproven):
            probe.literal_line(only_input + chrome, probe.TARGET)
        with self.assertRaises(probe.pixels.Unproven):
            probe.literal_line(target + words(probe.TARGET, 4, 368), probe.TARGET)

    def test_painted_ascii_glyph_registration_can_follow_a_unicode_prefix(self):
        text = "🧭-" + probe.TARGET
        tesseract = "\n".join(f"{char} {4*i} 8 {4*(i+1)} 24 0" for i, char in enumerate(text))
        glyphs = probe.glyphs(tesseract, (80, 180, 140, 200), 4)
        original = probe.unique_token(glyphs, probe.TARGET)
        self.assertEqual(original[0], (82, 194, 83, 198))
        self.assertEqual(probe.bounds(original[1:]), (83, 194, 104, 198))
        with self.assertRaises(probe.pixels.Unproven):
            probe.unique_token(glyphs + glyphs, probe.TARGET)
        with self.assertRaises(probe.pixels.Unproven):
            probe.glyphs("a 0 0 400 8 0", (80, 180, 140, 200), 4)

    def test_registration_uses_only_the_exclusive_preceding_glyph_ink(self):
        original = [(330, 517, 341, 525), (337, 515, 347, 525), (344, 513, 355, 528)]
        self.assertEqual(probe.headline_boxes(original), ((337, 513, 355, 528), (330, 517, 337, 525)))
        with self.assertRaises(probe.pixels.Unproven):
            probe.headline_boxes([(330, 517, 341, 525), (330, 515, 347, 525)])

    def test_hidden_only_input_does_not_count_as_revealed_sentinel(self):
        self.assertTrue(probe.no_hidden_echo(words(probe.HIDDEN_QUERY, 1)))
        self.assertFalse(probe.no_hidden_echo(words("sentinel-hidden-fixture-rule-tail", 3)))

    def cell(self, viewport):
        return {"viewport": viewport, "geometry": probe.native.VIEWPORTS[viewport],
                "checks": [{"step": step, "status": "observed", "frame_sha256": "c" * 64}
                           for step in sorted(probe.EXPECTED)],
                "synthetic_owner_audit": {"snapshot_reads": 4, "write_attempts_rejected": 0}}

    def test_both_actual_geometries_and_the_entire_path_are_required(self):
        standard, compact = self.cell("standard"), self.cell("compact")
        self.assertTrue(probe.passed([standard, compact]))
        self.assertFalse(probe.passed([standard, standard]))
        self.assertFalse(probe.passed([standard, {**compact, "geometry": (1180, 780)}]))
        checks = compact["checks"]
        self.assertFalse(probe.passed([standard, {**compact, "checks": checks[1:] + checks[-1:]}]))
        checks[0]["frame_sha256"] = ""
        self.assertFalse(probe.passed([standard, compact]))
        checks[0]["frame_sha256"] = "c" * 64
        checks[0]["status"] = "not-observed"
        self.assertFalse(probe.passed([standard, compact]))

    def test_zero_rejected_writes_and_a_real_read_are_required(self):
        standard, compact = self.cell("standard"), self.cell("compact")
        for reads, writes in ((0, 0), (4, 1)):
            compact["synthetic_owner_audit"] = {"snapshot_reads": reads, "write_attempts_rejected": writes}
            self.assertFalse(probe.passed([standard, compact]))


if __name__ == "__main__":
    unittest.main()
