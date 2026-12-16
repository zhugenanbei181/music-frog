#!/usr/bin/env python3
"""Refuse stale or incomplete pixel references in the parity manifest.

Every `ready` cell must cite two full SHA-256 values from the tracked corpus
index: one standard and one compact viewport. This guard checks the citation
and the indexed rows; it does not claim that the PNG bytes were recaptured or
re-verified. `scripts/parity/visual_receipts.py` remains that authority.
"""
from __future__ import annotations

import argparse
import csv
import shutil
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PARITY = ROOT / "scripts" / "parity"
sys.path.insert(0, str(PARITY))

from manifest_references import (  # noqa: E402
    Citation,
    parse_citation,
    read_corpus_index,
)

MANIFEST_FIELDS = (
    "feature_id",
    "surface",
    "status",
    "reason",
    "standard_scenario",
    "compact_scenario",
)
VIEWPORTS = (
    ("standard", "standard_scenario"),
    ("compact", "compact_scenario"),
)


@dataclass(frozen=True)
class Report:
    cells: int
    ready: int
    findings: tuple[str, ...]


def read_manifest(path: Path) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        fields = tuple(reader.fieldnames or ())
        if fields != MANIFEST_FIELDS:
            raise ValueError(f"{path}: expected columns {MANIFEST_FIELDS}")
        rows = list(reader)
    if not rows or any(None in row or any(value is None for value in row.values()) for row in rows):
        raise ValueError(f"{path}: empty or malformed manifest")
    return rows


def check(root: Path = ROOT, manifest_path: Path | None = None) -> Report:
    """Audit every ready citation against its corresponding corpus index."""
    path = manifest_path or root / "scripts/parity/cross_surface_manifest.tsv"
    rows = read_manifest(path)
    findings: list[str] = []
    indexes: dict[str, dict[str, dict[str, str]]] = {}
    corpus_errors: dict[str, str] = {}
    ready = 0
    for row in rows:
        if row["status"] != "ready":
            continue
        ready += 1
        cell = f"{row['surface']}/{row['feature_id']}"
        citation = parse_citation(row["reason"])
        if citation is None:
            findings.append(f"ready cell {cell} has no complete two-viewport corpus-manifest citation")
            continue
        surface = row["surface"]
        if surface not in indexes and surface not in corpus_errors:
            try:
                _index_path, indexes[surface] = read_corpus_index(root, surface)
            except (OSError, ValueError) as error:
                corpus_errors[surface] = str(error)
        if surface in corpus_errors:
            findings.append(f"ready cell {cell} cannot read its corpus manifest: {corpus_errors[surface]}")
            continue
        index = indexes[surface]
        for viewport, scenario_field in VIEWPORTS:
            scenario = row[scenario_field]
            cited = getattr(citation, viewport)
            corpus_row = index.get(scenario)
            if corpus_row is None:
                findings.append(f"ready cell {cell} cites {viewport} row {scenario}, but it is missing")
                continue
            if corpus_row["status"] != "ok":
                findings.append(
                    f"ready cell {cell} cites {viewport} row {scenario}, "
                    f"but its status is {corpus_row['status']}, not ok"
                )
                continue
            if corpus_row["sha256"] != cited:
                findings.append(
                    f"ready cell {cell} cites {viewport} SHA-256 {cited}, "
                    f"but corpus row {scenario} holds {corpus_row['sha256']}"
                )
    return Report(cells=len(rows), ready=ready, findings=tuple(findings))


def _write_tsv(path: Path, fields: tuple[str, ...], rows: list[dict[str, str]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


class GuardSelfTest(unittest.TestCase):
    """Plant every forbidden reference shape and require a finding."""

    def fixture(
        self,
        *,
        standard_status: str = "ok",
        standard_row: bool = True,
        citation: bool = True,
        cited_standard: str = "a" * 64,
        corpus_standard_sha: str = "a" * 64,
    ) -> tuple[Path, Path]:
        directory = Path(tempfile.mkdtemp(prefix="parity-reference-guard-"))
        self.addCleanup(shutil.rmtree, directory, True)
        corpus = directory / ".evidence/corpora/0.80/nsh/manifest.tsv"
        corpus_rows = []
        if standard_row:
            corpus_rows.append({
                "scenario": "widget-standard",
                "sha256": corpus_standard_sha,
                "status": standard_status,
            })
        corpus_rows.append({
            "scenario": "widget-compact",
            "sha256": "b" * 64,
            "status": "ok",
        })
        _write_tsv(
            corpus,
            ("scenario", "sha256", "status"),
            corpus_rows,
        )
        reason = "Shared widget behavior"
        if citation:
            reason += Citation(cited_standard, "b" * 64).render()
        manifest = directory / "scripts/parity/cross_surface_manifest.tsv"
        _write_tsv(
            manifest,
            MANIFEST_FIELDS,
            [{
                "feature_id": "widget",
                "surface": "nsh",
                "status": "ready",
                "reason": reason,
                "standard_scenario": "widget-standard",
                "compact_scenario": "widget-compact",
            }],
        )
        return directory, manifest

    def test_a_complete_pair_passes(self) -> None:
        root, manifest = self.fixture()
        self.assertEqual(check(root, manifest).findings, ())

    def test_a_missing_viewport_row_is_rejected(self) -> None:
        root, manifest = self.fixture(standard_row=False)
        self.assertTrue(any("standard row widget-standard, but it is missing" in item
                            for item in check(root, manifest).findings))

    def test_a_mismatched_sha_is_rejected(self) -> None:
        root, manifest = self.fixture(corpus_standard_sha="c" * 64)
        self.assertTrue(any("cites standard SHA-256" in item and "corpus row widget-standard holds" in item
                            for item in check(root, manifest).findings))

    def test_a_missing_citation_is_rejected(self) -> None:
        root, manifest = self.fixture(citation=False)
        self.assertTrue(any("no complete two-viewport corpus-manifest citation" in item
                            for item in check(root, manifest).findings))

    def test_a_non_ok_row_is_rejected(self) -> None:
        root, manifest = self.fixture(standard_status="failed")
        self.assertTrue(any("status is failed, not ok" in item
                            for item in check(root, manifest).findings))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("report", "enforce"), default="report")
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        result = unittest.TextTestRunner(verbosity=1).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(GuardSelfTest)
        )
        return 0 if result.wasSuccessful() else 1
    try:
        report = check(args.root, args.manifest)
    except (OSError, ValueError) as error:
        print(f"parity reference guard: error: {error}", file=sys.stderr)
        return 2
    print(
        f"parity reference guard: cells={report.cells} ready={report.ready} "
        f"findings={len(report.findings)}"
    )
    for finding in report.findings:
        print(f"violation: {finding}")
    return 1 if args.mode == "enforce" and report.findings else 0


if __name__ == "__main__":
    raise SystemExit(main())
