#!/usr/bin/env python3
"""Export `ready` parity references from the tracked corpus manifests.

This is an index rewrite, not a screenshot recapture. A cell stays `ready` only
when both viewport scenarios exist with `status=ok`; otherwise it is downgraded
to `implemented` and the reason names the missing proof.
"""
from __future__ import annotations

import argparse
import csv
import io
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

from manifest_references import (
    CITATION_RE,
    Citation,
    SHA256,
    read_corpus_index,
)

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "scripts/parity/cross_surface_manifest.tsv"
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
LEGACY_RECEIPT = re.compile(
    r";(?:"
    r" the acceptance certifies both viewports with verified pixel receipts\."
    r"| the acceptance certified both viewports with verified pixel receipts.*"
    r"| the sheet activates in both viewports and the real pixels are certified .*"
    r")$"
)


@dataclass
class ExportReport:
    """The observable before/after state of one deterministic export."""

    ready_before: dict[str, int] = field(default_factory=dict)
    ready_after: dict[str, int] = field(default_factory=dict)
    downgraded: list[str] = field(default_factory=list)
    rewritten: int = 0
    changed_rows: int = 0

    @property
    def ready_before_total(self) -> int:
        return sum(self.ready_before.values())

    @property
    def ready_after_total(self) -> int:
        return sum(self.ready_after.values())


def read_manifest(path: Path) -> tuple[list[str], list[dict[str, str]]]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        fields = tuple(reader.fieldnames or ())
        if fields != MANIFEST_FIELDS:
            raise ValueError(f"{path}: expected columns {MANIFEST_FIELDS}")
        rows = list(reader)
    if not rows or any(None in row or any(value is None for value in row.values()) for row in rows):
        raise ValueError(f"{path}: empty or malformed manifest")
    return list(fields), rows


def business_description(reason: str) -> str:
    """Remove only a receipt claim, preserving the business/freshness statement."""
    description = CITATION_RE.sub("", reason)
    description = LEGACY_RECEIPT.sub("", description).strip()
    if not description:
        raise ValueError("ready cell has no business description")
    if "PNG SHA-256" in description or "verified pixel receipts" in description \
            or "real pixels are certified" in description:
        raise ValueError(f"unrecognized stale receipt clause: {reason}")
    return description


def viewport_receipt(index: dict[str, dict[str, str]], scenario: str, viewport: str) -> tuple[str | None, str | None]:
    """Return `(sha, missing-or-failure reason)` for one viewport scenario."""
    row = index.get(scenario)
    if row is None:
        return None, f"{viewport} scenario {scenario}"
    if row["status"] != "ok":
        return None, f"{viewport} scenario {scenario} has status {row['status']}, not ok"
    if SHA256.fullmatch(row["sha256"]) is None:
        raise ValueError(f"{scenario}: corpus row carries an invalid SHA-256")
    return row["sha256"], None


def render_tsv(rows: list[dict[str, str]]) -> str:
    output = io.StringIO()
    writer = csv.DictWriter(
        output,
        fieldnames=MANIFEST_FIELDS,
        delimiter="\t",
        lineterminator="\n",
        extrasaction="raise",
    )
    writer.writeheader()
    writer.writerows(rows)
    return output.getvalue()


def export(root: Path = ROOT, manifest_path: Path | None = None) -> ExportReport:
    """Rewrite every ready row from the tracked corpus index."""
    path = manifest_path or root / "scripts/parity/cross_surface_manifest.tsv"
    fields, rows = read_manifest(path)
    report = ExportReport()
    indexes: dict[str, dict[str, dict[str, str]]] = {}
    for row in rows:
        if row["status"] == "ready":
            surface = row["surface"]
            report.ready_before[surface] = report.ready_before.get(surface, 0) + 1
            if surface not in indexes:
                _index_path, indexes[surface] = read_corpus_index(root, surface)
    original = render_tsv(rows)
    for row in rows:
        if row["status"] != "ready":
            continue
        surface = row["surface"]
        description = business_description(row["reason"])
        receipts, missing = {}, []
        for viewport, scenario_field in VIEWPORTS:
            sha, problem = viewport_receipt(indexes[surface], row[scenario_field], viewport)
            if problem is not None:
                missing.append(problem)
            else:
                receipts[viewport] = sha
        if missing:
            row["status"] = "implemented"
            row["reason"] = (
                f"{description}; corpus manifest has no ok row for "
                f"{' and '.join(missing)} on {surface}; the ready claim is withdrawn "
                "until both viewport references exist."
            )
            report.downgraded.append(f"{surface}/{row['feature_id']}")
        else:
            citation = Citation(receipts["standard"], receipts["compact"])
            row["reason"] = f"{description}{citation.render()}"
            report.rewritten += 1
    for row in rows:
        if row["status"] == "ready":
            report.ready_after[row["surface"]] = report.ready_after.get(row["surface"], 0) + 1
    output = render_tsv(rows)
    if output != original:
        temporary = path.with_name(path.name + ".tmp")
        temporary.write_text(output, encoding="utf-8")
        temporary.replace(path)
        report.changed_rows = sum(
            1
            for before, after in zip(
                csv.DictReader(io.StringIO(original), delimiter="\t"),
                rows,
                strict=True,
            )
            if before != after
        )
    if tuple(fields) != MANIFEST_FIELDS:
        raise AssertionError("manifest columns changed during export")
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--manifest", type=Path)
    args = parser.parse_args(argv)
    try:
        report = export(args.root, args.manifest)
    except (OSError, ValueError) as error:
        print(f"manifest reference export: error: {error}", file=sys.stderr)
        return 2
    before = " ".join(f"{surface}={report.ready_before.get(surface, 0)}"
                      for surface in ("iced", "bevy", "slint"))
    after = " ".join(f"{surface}={report.ready_after.get(surface, 0)}"
                     for surface in ("iced", "bevy", "slint"))
    print(
        f"manifest reference export: ready before {report.ready_before_total} "
        f"({before}); ready after {report.ready_after_total} ({after}); "
        f"rewritten={report.rewritten} downgraded={len(report.downgraded)} "
        f"changed_rows={report.changed_rows}"
    )
    for cell in report.downgraded:
        print(f"  downgraded: {cell}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
