"""SPACEUTIL-019: primary rows clipped below an otherwise full page."""
import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import space_utilization as judge
from content_visibility import read_content, visibility_error


class ContentVisibilityTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.marker = self.root / "marker.log"

    def check_line(self, line, **shape):
        self.marker.write_text("CAPTURE_READY page=connections\n" + line, encoding="utf-8")
        return visibility_error(read_content(self.marker, 30, 430), shape)

    def test_physical_body_is_half_open(self):
        for y, visible in ((29, False), (30, True), (429, True), (430, False), (480, False)):
            with self.subTest(y=y):
                reason = self.check_line(f"CAPTURE_CONTENT state=visible first_row_y_px={y}")
                self.assertEqual(reason is None, visible)

    def test_exported_cap_is_relative_to_body(self):
        line = "CAPTURE_CONTENT state=visible first_row_y_px=130"
        self.assertIsNone(self.check_line(line, first_row_top_limit_pct=25))
        self.assertIn("exceeds", self.check_line(line, first_row_top_limit_pct=24))
        for value in (None, False, "25", -1, 101, float("nan")):
            with self.subTest(value=value):
                self.assertIn("invalid exported", self.check_line(line, first_row_top_limit_pct=value))

    def test_no_marker_is_not_visible(self):
        self.assertIsNone(self.check_line(""))
        self.assertEqual(read_content(self.marker, 30, 430), {"state": "unmeasured"})
        self.assertIn("missing", self.check_line("", first_row_top_limit_pct=100))

    def test_refuses_malformed_and_duplicate_evidence(self):
        hidden = "CAPTURE_CONTENT state=hidden"
        for line in ("CAPTURE_CONTENT", hidden + " first_row_y_px=60",
                     hidden + "\n" + hidden, "CAPTURE_CONTENT state=visible",
                     "CAPTURE_CONTENT state=visible first_row_y_px=nan"):
            with self.subTest(line=line):
                self.assertIn("malformed", self.check_line(line))

    def test_cli_rejects_filled_frame_with_content_below_fold(self):
        image = judge._canvas(720, 480)
        chrome = judge._chrome(720, 480)
        _, _, left, right, top, end = judge.content_box(720, 480, chrome)
        judge._fill(image, top, end, left, right, judge.CARD)
        run = judge._write_run(self.root, {"compact": image},
                               {"compact": "connections"}, chrome=chrome)
        self.assertEqual(judge.measure(run)[0]["unused_pct"], 0.0)
        marker = run / "compact" / judge.CHROME_FILE
        with marker.open("a", encoding="utf-8") as log:
            log.write("CAPTURE_CONTENT state=visible first_row_y_px=480\n")
        error = io.StringIO()
        with contextlib.redirect_stderr(error), patch.object(
                judge, "read_debt", return_value={"frames": {}, "rail": {}}):
            self.assertEqual(judge.main(["--run", str(run), "--enforce"]), 1)
        self.assertIn("compact: content_visible: first row", error.getvalue())

    def test_hidden_has_no_debt_escape(self):
        self.assertIn("hidden", self.check_line("CAPTURE_CONTENT state=hidden"))

    def test_archived_export_names_only_existing_scenes_with_matching_shapes(self):
        import csv
        import json
        from matrix_size import ARCHIVED_MATRIX
        from page_structure_version import PAGE_STRUCTURE_EXPORT_VERSION

        document = json.loads(judge.PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
        self.assertEqual(document["version"], PAGE_STRUCTURE_EXPORT_VERSION)
        policy = document["primary_content"]
        self.assertEqual(set(policy["scenarios"]), set(ARCHIVED_MATRIX))
        for surface, path in ARCHIVED_MATRIX.items():
            with (judge.ROOT / path).open(encoding="utf-8", newline="") as stream:
                rows = {row["name"]: row for row in csv.DictReader(stream, delimiter="\t")}
            for name in policy["scenarios"][surface]:
                row = rows[name]
                self.assertEqual(row.get("shape", row["page"]), policy["page"])

    def test_required_rows_cannot_disappear_or_borrow_a_different_page(self):
        import json
        from content_visibility import required_content_findings

        policy = json.loads(judge.PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))["primary_content"]
        for surface, names in policy["scenarios"].items():
            def findings(frames):
                return required_content_findings(frames, policy, surface, full_batch=True)

            frames = [dict(scenario=name, page=policy["page"],
                           content_visible={"state": "visible", "first_row_y_px": 50,
                                            "body_top_px": 30, "body_end_px": 430})
                      for name in names]
            self.assertEqual(findings(frames), [])
            self.assertIn("missing primary-content frame", findings(frames[1:])[0])
            self.assertTrue(findings([{**frames[0], "page": "logs"}, *frames[1:]]))
            frames[0]["content_visible"] = {"state": "unmeasured"}
            self.assertIn("missing required receipt", findings(frames)[0])
            for malformed in ({}, {**policy, "first_row_upper_bound": "unknown"}):
                self.assertTrue(required_content_findings(frames, malformed, surface, full_batch=True))

    def test_cli_requires_an_iced_table_marker_even_in_a_targeted_run(self):
        name = "connections-table-compact"
        image = judge._canvas(720, 480)
        run = judge._write_run(self.root, {name: image}, {name: "connections"},
                               chrome=judge._chrome(720, 480))
        error = io.StringIO()
        with contextlib.redirect_stderr(error):
            self.assertEqual(judge.main(["--surface", "iced", "--run", str(run), "--enforce"]), 1)
        self.assertIn(f"{name}: content_visible: missing required receipt", error.getvalue())

    def test_new_surface_does_not_inherit_archived_exceptions(self):
        image = judge._canvas(720, 480)
        run = judge._write_run(self.root, {"trial": image}, {"trial": "logs"},
                               chrome=judge._chrome(720, 480))
        for surface in ("nsh", "slint"):
            with self.subTest(surface=surface), contextlib.redirect_stderr(io.StringIO()), patch.object(
                    judge, "read_debt", side_effect=AssertionError("must not inherit archived debt")):
                self.assertEqual(judge.main(["--current", "--surface", surface,
                                             "--run", str(run), "--enforce"]), 1)

    def test_named_full_batch_cannot_hide_missing_required_frames(self):
        image = judge._canvas(720, 480)
        run = judge._write_run(self.root, {"other": image}, {"other": "logs"},
                               chrome=judge._chrome(720, 480))
        error = io.StringIO()
        with contextlib.redirect_stderr(error), patch.object(
                judge, "scenario_count", return_value=1):
            self.assertEqual(judge.main(["--surface", "iced", "--run", str(run), "--enforce"]), 1)
        self.assertIn("connections-table-compact: missing primary-content frame", error.getvalue())
