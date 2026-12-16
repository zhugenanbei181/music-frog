"""SPACEUTIL-025 synthetic requests are not published screenshots."""
import csv
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stage_proxy_layout_matrix as plan


class ProxyLayoutMatrix(unittest.TestCase):
    def test_exact_fixtures_and_unchanged_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "trial"
            originals = {rel: (plan.ROOT / rel).read_bytes() for rel in plan.CANONICAL_MATRIX.values()}
            plan.stage(target)
            for surface, rel in plan.CANONICAL_MATRIX.items():
                self.assertEqual((plan.ROOT / rel).read_bytes(), originals[rel])
                name = "proxies-forest" if surface == "slint" else "proxies-group-expanded-compact"
                original = list(csv.DictReader(originals[rel].decode().splitlines(), delimiter="\t"))
                expected = next(row for row in original if row["name"] == name)
                expected["window_size"] = "720x480"
                with (target / rel).open(encoding="utf-8", newline="") as stream:
                    reader = csv.DictReader(stream, delimiter="\t")
                    self.assertEqual(reader.fieldnames, list(expected))
                    self.assertEqual(list(reader), [expected])
                self.assertEqual(expected["skin"], "forest")
                self.assertEqual(expected["page"], "proxies")
            with self.assertRaises(FileExistsError):
                plan.stage(target)

    def test_shared_pair_has_no_surface_specific_interaction(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "pair"
            plan.stage(target, shared=True)
            for rel in plan.CANONICAL_MATRIX.values():
                with (target / rel).open(encoding="utf-8", newline="") as stream:
                    row, = csv.DictReader(stream, delimiter="\t")
                self.assertEqual(row["name"], "proxies-forest")
                self.assertEqual(row["page"], "proxies")
                self.assertEqual(row["skin"], "forest")
                self.assertEqual(row["window_size"], "720x480")
                self.assertFalse(row.get("interaction"))

    def test_bad_seed_rejected_before_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts/parity").mkdir(parents=True)
            for rel in plan.CANONICAL_MATRIX.values():
                (root / rel).write_bytes((plan.ROOT / rel).read_bytes())
            path = root / plan.CANONICAL_MATRIX["nsh"]
            lines = path.read_text().splitlines(keepends=True)
            row = next(line for line in lines if line.startswith(plan.EXPANDED + "\t"))
            for replacement in ("", row + row, row.replace("forest", "other"),
                                row.replace("720x480", "1180x780"),
                                row.replace("\tproxies-group-expanded\t", "\t\t")):
                path.write_text("".join(lines).replace(row, replacement))
                with self.assertRaises(ValueError):
                    plan.stage(root / "trial", root)
                self.assertFalse((root / "trial").exists())


if __name__ == "__main__":
    unittest.main()
