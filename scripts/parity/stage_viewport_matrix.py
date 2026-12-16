#!/usr/bin/env python3
"""Stage SPACEUTIL-021 capture inputs, never receipts or canonical aliases.

Use a new directory, e.g. python3 scripts/parity/stage_viewport_matrix.py /tmp/viewports
Then use INFILTRATOR_CAPTURE_MATRIX=/tmp/viewports/scripts/parity/capture_nsh_scenarios.tsv
with the matching capture script for a trial. Trial runs are not publications.
Promote the matrices only together with a real full recapture and alias refresh.
"""
from __future__ import annotations

import argparse
import csv
import json
from pathlib import Path

from matrix_size import CANONICAL_MATRIX, ROOT, matrix_scenario_count

PAGES = ("overview", "proxies", "profiles", "settings", "connections", "rules")
EXPORT = Path("crates/infiltrator-contract/assets/page-structure.json")


def missing_buckets(rows: list[dict[str, str]], contract: dict) -> list[str]:
    """Check requested dimensions, not painted frames or nav-tail measurements."""
    sizes = [tuple(map(int, row["window_size"].split("x"))) for row in rows]
    missing = []
    bands = contract["navigation_limits"]["nav_tail_limits"]["bands"]
    for axis, buckets, index in (("width", contract["tiers"], 0), ("height", bands, 1)):
        if not buckets:
            raise ValueError(f"no exported {axis} buckets")
        for bucket in buckets:
            lo, hi = bucket[f"min_{axis}_px"], bucket[f"max_{axis}_px"]
            if not any(lo <= size[index] and (hi is None or size[index] < hi) for size in sizes):
                missing.append(f"{axis}:{bucket['id']}")
    return missing


def staged_rows(surface: str, source: list[dict[str, str]]) -> list[dict[str, str]]:
    """Keep the surface's selectors and every fixture column of its forest rows."""
    by_name = {row["name"]: row for row in source}
    if len(by_name) != len(source):
        raise ValueError(f"{surface}: duplicate scenario name")
    sizes = ["1440x900", "1600x1200"]
    if surface == "nsh":
        sizes.append("400x800")
    for page in PAGES:
        seed = by_name[f"{page}-forest"]
        for size in sizes:
            name = f"viewport-{page}-{size}"
            row = dict(seed, name=name, window_size=size)
            if by_name.setdefault(name, row) != row:
                raise ValueError(f"{surface}: conflicting scenario {name}")
    return list(by_name.values())


def stage(destination: Path, root: Path = ROOT) -> None:
    contract = json.loads((root / EXPORT).read_text(encoding="utf-8"))
    plans = {}
    for surface, relative in CANONICAL_MATRIX.items():
        with (root / relative).open(encoding="utf-8", newline="") as stream:
            reader = csv.DictReader(stream, delimiter="\t")
            rows = staged_rows(surface, list(reader))
            fields = reader.fieldnames
        missing = missing_buckets(rows, contract)
        if missing:
            raise ValueError(f"{surface}: missing requested dimensions: {missing}")
        plans[surface] = relative, fields, rows

    destination.mkdir(parents=True, exist_ok=False)
    for surface, (relative, fields, rows) in plans.items():
        path = destination / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("x", encoding="utf-8", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=fields, delimiter="\t", lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        print(f"{surface}: {matrix_scenario_count(surface, destination)} requested, "
              f"no pixels verified: {path}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="new directory for trial matrices")
    stage(parser.parse_args().destination)
