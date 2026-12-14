#!/usr/bin/env python3
"""Check the measured tiers of a synthetic trial; never publish a corpus."""
from __future__ import annotations

import json
import sys

from stage_viewport_matrix import EXPORT, ROOT, missing_buckets


def tier_coverage_findings(frames: list[dict], contract: dict) -> list[str]:
    """Use PNG sizes from measure(), not the requested TSV dimensions.

    A dock-only phone frame can exercise its width tier but not the rail's
    trailing-ground cap. Count only measured navigation columns for heights.
    """
    measured = [{"window_size": f["size"]} for f in frames if f.get("chrome")]
    rails = [{"window_size": f["size"]} for f in frames
             if f.get("chrome") and "nav_tail_pct" in f]
    return ([item for item in missing_buckets(measured, contract) if item.startswith("width:")]
            + [item for item in missing_buckets(rails, contract) if item.startswith("height:")])


def main() -> int:
    frames = json.load(sys.stdin)["results"]
    contract = json.loads((ROOT / EXPORT).read_text(encoding="utf-8"))
    missing = tier_coverage_findings(frames, contract)
    # Only synthetic case identifiers, geometry, and aggregate rail measurements.
    # Do not print image bytes, captured strings, or host information.
    for name in ("chrome_band_pct", "void_pct"):
        rails = [frame for frame in frames if name in frame]
        if rails:
            worst = max(frame[name] for frame in rails)
            for frame in rails:
                if frame[name] == worst:
                    print(json.dumps({k: frame[k] for k in ("scenario", "size", name)}))
    for item in missing:
        print(f"missing measured trial bucket: {item}", file=sys.stderr)
    return int(bool(missing))


if __name__ == "__main__":
    raise SystemExit(main())
