"""Check capture requests only. These tests do not create screenshot evidence."""
import csv
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stage_viewport_matrix as plan


def read_rows(path):
    with path.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


class StageViewportMatrixTests(unittest.TestCase):
    def test_every_surface_preserves_old_rows_and_extends_six_pages(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "trial"
            plan.stage(out)
            for surface, relative in plan.CANONICAL_MATRIX.items():
                with self.subTest(surface=surface):
                    old = read_rows(plan.ROOT / relative)
                    rows = read_rows(out / relative)
                    self.assertEqual(rows[:len(old)], old)
                    self.assertEqual(plan.matrix_scenario_count(surface, out), len(rows))
                    self.assertEqual(plan.staged_rows(surface, rows), rows)
                    by_name = {row["name"]: row for row in rows}
                    for page in plan.PAGES:
                        sizes = ["1440x900", "1600x1200"]
                        if surface == "iced":
                            sizes.append("400x800")
                        for size in sizes:
                            name = f"viewport-{page}-{size}"
                            self.assertEqual(by_name[name], dict(by_name[f"{page}-forest"],
                                                               name=name, window_size=size))
            with self.assertRaises(FileExistsError):
                plan.stage(out)

    def test_removing_entire_requested_bucket_is_detected(self):
        contract = json.loads((plan.ROOT / plan.EXPORT).read_text(encoding="utf-8"))
        rows = [{"window_size": size} for size in
                ("400x800", "720x480", "1180x780", "1440x900", "1600x1200")]
        self.assertEqual(plan.missing_buckets(rows, contract), [])
        for size, expected in (("400x800", "width:compact"), ("1440x900", "height:tall"),
                               ("1600x1200", "height:reference")):
            changed = [row for row in rows if row["window_size"] != size]
            self.assertIn(expected, plan.missing_buckets(changed, contract))
        self.assertIn("width:ultra", plan.missing_buckets(rows[:-2], contract))

    def test_collision_cannot_overwrite_a_surface_fixture(self):
        rows = read_rows(plan.ROOT / plan.CANONICAL_MATRIX["iced"])
        rows = [r for r in rows if r["name"] != "viewport-overview-1440x900"]
        rows.append(dict(rows[0], name="viewport-overview-1440x900", page="other"))
        with self.assertRaisesRegex(ValueError, "conflicting scenario"):
            plan.staged_rows("iced", rows)


if __name__ == "__main__":
    unittest.main()
