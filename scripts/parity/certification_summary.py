#!/usr/bin/env python3
"""Summarise one acceptance run: the certified matrix and the missing capabilities.

The verdict comes from the acceptance run alone.  This helper only *names*
what an uncertified cell still needs. It never infers interaction support
from production source, a page mapping or another UI.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from surface_catalogue import PRODUCT_LINE, SURFACES


def missing_capability(cell):
    """What the surface still has to implement for this cell."""
    reason = cell.get("reason", "")
    if reason.startswith("no behaviour anchor"):
        return ("the registry has no proven behaviour anchor for this business on this surface; "
                "the surface needs a scenario test that drives the real control")
    if reason.startswith("behaviour anchor"):
        return ("the declared behaviour anchor does not pass in this build; "
                "the surface's scenario test has to drive the real interaction")
    if reason.startswith("surface panic"):
        return (f"the surface crashed while activating the business: {reason}; "
                "the interaction capture must not panic when the capability provider is unavailable")
    if reason.startswith("capture failed (environment)"):
        return (f"the private capture stack could not produce the pixels: {reason}; "
                "this is an environment fault, not a product verdict")
    if reason.startswith("capture failed"):
        return (f"the private capture stack could not produce the pixels: {reason}; "
                "this is an environment or capture-stack fault, not a product verdict")
    if reason.startswith("missing interaction bounds") or reason.startswith("wrong page") \
            or reason.startswith("wrong viewport") or reason.startswith("route-only"):
        return (f"the surface published no usable activation for this business: {reason}; "
                "the surface has to activate the business and report its native bounds")
    if reason.startswith("no demo interaction"):
        return f"{reason}; the run did not demonstrate activation beyond the baseline"
    return reason


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path, help="the acceptance run directory")
    parser.add_argument("--markdown", action="store_true", help="print a markdown table")
    args = parser.parse_args()
    report = json.loads((args.run / "certification.json").read_text())
    if report.get("product_line") != PRODUCT_LINE or not set(report["surfaces"]) <= set(SURFACES):
        parser.error("not a current NSH/Slint acceptance report")

    pairs = report["pairs"]
    certified = [pair for pair in pairs.values() if pair["status"] == "certified"]
    uncertified = [pair for pair in pairs.values() if pair["status"] != "certified"]
    cells = {(cell["feature_id"], cell["surface"], cell["viewport"]): cell for cell in report["cells"]}

    print(f"run: {args.run}")
    print(f"certified cells {report['certified_cells']}/{len(report['cells'])}; "
          f"certified business/surface pairs {len(certified)}/{len(pairs)}")
    for surface, state in report.get("not_certifiable_surfaces", {}).items():
        print(f"not certifiable: {surface}: {state['reason']}")

    print("\n## certified matrix (receipt identities)")
    for key in report["certified_pairs"]:
        feature, surface = key.split("/")
        for viewport in ("standard", "compact"):
            cell = cells[(feature, surface, viewport)]
            print(f"{key}\t{viewport}\t{cell['sha256']}\t{cell['build_id']}\t{cell['image']}")
    if args.markdown:
        print("\n| business | surface | standard | compact |")
        print("| --- | --- | --- | --- |")
        for key in report["certified_pairs"]:
            feature, surface = key.split("/")
            standard = cells[(feature, surface, "standard")]
            compact = cells[(feature, surface, "compact")]
            print(f"| {feature} | {surface} | `{standard['sha256'][:16]}…` | `{compact['sha256'][:16]}…` |")

    print("\n## not-certified matrix (missing capability)")
    for key in report["uncertified_pairs"]:
        feature, surface = key.split("/")
        cell = cells.get((feature, surface, "standard"))
        reason = cell.get("reason", "") if cell else ""
        print(f"{key}\t{reason}")
        print(f"\t{missing_capability(cell) if cell else reason}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
