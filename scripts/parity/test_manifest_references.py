"""Tests for deterministic corpus-manifest reference export."""
from __future__ import annotations

import csv
import shutil
import tempfile
import unittest
from pathlib import Path

from export_manifest_references import export
from manifest_references import Citation, parse_citation

MANIFEST_FIELDS = (
    "feature_id",
    "surface",
    "status",
    "reason",
    "standard_scenario",
    "compact_scenario",
)


def write_tsv(path: Path, fields: tuple[str, ...], rows: list[dict[str, str]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def read_rows(path: Path) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle, delimiter="\t"))


class ManifestReferenceExportTest(unittest.TestCase):
    def fixture(
        self,
        *,
        status: str = "ready",
        reason: str = "Shared widget behavior",
        standard_status: str = "ok",
        include_standard: bool = True,
    ) -> tuple[Path, Path]:
        root = Path(tempfile.mkdtemp(prefix="manifest-reference-export-"))
        self.addCleanup(shutil.rmtree, root, True)
        corpus_rows = [
            {"scenario": "widget-standard", "sha256": "a" * 64, "status": standard_status},
            {"scenario": "widget-compact", "sha256": "b" * 64, "status": "ok"},
        ]
        if not include_standard:
            corpus_rows.pop(0)
        write_tsv(
            root / ".evidence/corpora/0.81/nsh/manifest.tsv",
            ("scenario", "sha256", "status"),
            corpus_rows,
        )
        manifest = root / "scripts/parity/cross_surface_manifest.tsv"
        write_tsv(
            manifest,
            MANIFEST_FIELDS,
            [{
                "feature_id": "widget",
                "surface": "nsh",
                "status": status,
                "reason": reason,
                "standard_scenario": "widget-standard",
                "compact_scenario": "widget-compact",
            }],
        )
        return root, manifest

    def test_both_rows_produce_exact_full_length_citations(self) -> None:
        root, manifest = self.fixture()
        report = export(root, manifest)
        row = read_rows(manifest)[0]
        citation = parse_citation(row["reason"])
        self.assertEqual(row["status"], "ready")
        self.assertEqual(row["reason"].split(";", 1)[0], "Shared widget behavior")
        self.assertEqual(citation, Citation("a" * 64, "b" * 64))
        self.assertEqual(report.downgraded, [])
        self.assertEqual(report.ready_before_total, 1)
        self.assertEqual(report.ready_after_total, 1)

    def test_a_second_export_is_byte_identical(self) -> None:
        root, manifest = self.fixture()
        export(root, manifest)
        first = manifest.read_bytes()
        report = export(root, manifest)
        self.assertEqual(manifest.read_bytes(), first)
        self.assertEqual(report.rewritten, 1)
        self.assertEqual(report.changed_rows, 0)

    def test_a_missing_viewport_row_downgrades_and_names_it(self) -> None:
        root, manifest = self.fixture(include_standard=False)
        report = export(root, manifest)
        row = read_rows(manifest)[0]
        self.assertEqual(row["status"], "implemented")
        self.assertIn("standard scenario widget-standard", row["reason"])
        self.assertEqual(report.downgraded, ["nsh/widget"])
        self.assertEqual(report.ready_after_total, 0)

    def test_a_non_ok_viewport_row_downgrades_and_names_it(self) -> None:
        root, manifest = self.fixture(standard_status="failed")
        export(root, manifest)
        row = read_rows(manifest)[0]
        self.assertEqual(row["status"], "implemented")
        self.assertIn("standard scenario widget-standard has status failed, not ok", row["reason"])

    def test_a_stale_truncated_receipt_is_replaced_not_retained(self) -> None:
        stale = (
            "Shared widget behavior; the acceptance certified both viewports "
            "with verified pixel receipts (PNG SHA-256 deadbeef…/cafebabe…)"
        )
        root, manifest = self.fixture(reason=stale)
        export(root, manifest)
        reason = read_rows(manifest)[0]["reason"]
        self.assertNotIn("deadbeef", reason)
        self.assertNotIn("…", reason)
        self.assertEqual(parse_citation(reason), Citation("a" * 64, "b" * 64))

    def test_implemented_rows_are_not_rewritten(self) -> None:
        reason = "Shared widget behavior; only implemented so far"
        root, manifest = self.fixture(status="implemented", reason=reason)
        export(root, manifest)
        self.assertEqual(read_rows(manifest)[0]["reason"], reason)


if __name__ == "__main__":
    unittest.main()
