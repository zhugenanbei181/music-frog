"""Stage the same synthetic medium proxy fixture for two separate layout runs.

Pass the new directory's scripts/capture_<surface>_scenarios.tsv as
INFILTRATOR_CAPTURE_MATRIX. Select grid or compact-list at capture time, not
here. This diagnostic does not publish a corpus or certify actual geometry.
"""
from __future__ import annotations

import argparse
import csv
from pathlib import Path

from matrix_size import CANONICAL_MATRIX, ROOT

SIZE = "720x480"
EXPANDED = "proxies-group-expanded-compact"


def fixture(surface: str, path: Path, *, shared: bool = False) -> tuple[list[str], dict[str, str]]:
    # Bevy derives its interaction from the name; don't rename either peer.
    # Slint's plain demo page already opens GLOBAL, unlike its workbench.
    slint = surface == "slint"
    name = "proxies-forest" if slint or shared else EXPANDED
    with path.open(encoding="utf-8", newline="") as stream:
        reader = csv.DictReader(stream, delimiter="\t")
        matches = [row for row in reader if row["name"] == name]
        fields = reader.fieldnames
    if not fields or len(matches) != 1:
        raise ValueError(f"{surface}: expected one {name} fixture")
    row = matches[0]
    required = {"page": "proxies", "skin": "forest"}
    if shared:
        required["window_size"] = "1180x780"
        if not slint:
            required["shape"] = "proxies"
        if surface == "iced":
            required["interaction"] = ""
    if slint:
        required.update(interaction="", sidebar_expansion="expanded", locale="zh-CN")
    elif not shared:
        required.update(shape="proxies_workbench", window_size=SIZE)
        if surface == "iced":
            required["interaction"] = "proxies-group-expanded"
    if (None in row or None in row.values() or "window_size" not in fields
            or any(row.get(key) != value for key, value in required.items())):
        raise ValueError(f"{surface}: unexpected {name} route or fixture")
    return fields, dict(row, window_size=SIZE)


def stage(destination: Path, root: Path = ROOT, *, shared: bool = False) -> None:
    plans = {path: fixture(surface, root / path, shared=shared)
             for surface, path in CANONICAL_MATRIX.items()}
    destination.mkdir(parents=True, exist_ok=False)
    for relative, (fields, row) in plans.items():
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("x", encoding="utf-8", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=fields, delimiter="\t", lineterminator="\n")
            writer.writeheader()
            writer.writerow(row)
        print(f"{relative}: requested {row['name']} forest {SIZE}; pixels not verified")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path, help="new diagnostic directory")
    parser.add_argument("--shared", action="store_true", help="use the plain proxy route on all surfaces")
    args = parser.parse_args()
    stage(args.destination, shared=args.shared)
