"""Read a surface's optional primary-content receipt, never infer it from ink.

CAPTURE_CONTENT state=visible first_row_y_px=N uses the same window-pixel
coordinates as the measured page body. A hidden primary region publishes
CAPTURE_CONTENT state=hidden. Legacy captures have no verdict, not a positive
observation. A slug declaring first_row_top_limit_pct requires a receipt.
"""
from __future__ import annotations

import math
import re
from pathlib import Path
from typing import Literal, TypedDict


class Visible(TypedDict):
    state: Literal["visible"]
    first_row_y_px: int
    body_top_px: int
    body_end_px: int


class Other(TypedDict):
    state: Literal["unmeasured", "hidden", "invalid"]


Receipt = Visible | Other


def read_content(marker: Path, top: int, end: int) -> Receipt:
    """Use a single, unambiguous marker. The body interval is half open."""
    lines = [line for line in marker.read_text(encoding="utf-8").splitlines()
             if line.split(maxsplit=1)[:1] == ["CAPTURE_CONTENT"]]
    if not lines:
        return {"state": "unmeasured"}
    if len(lines) != 1:
        return {"state": "invalid"}
    if lines[0] == "CAPTURE_CONTENT state=hidden":
        return {"state": "hidden"}
    match = re.fullmatch(r"CAPTURE_CONTENT state=visible first_row_y_px=([0-9]+)", lines[0])
    if not match:
        return {"state": "invalid"}
    try:
        first = int(match[1])
    except ValueError:
        return {"state": "invalid"}
    return {"state": "visible", "first_row_y_px": first,
            "body_top_px": int(top), "body_end_px": int(end)}


def visibility_error(receipt: Receipt, shape: dict) -> str | None:
    """No local design cap: only the physical fold and the contract apply."""
    key = "first_row_top_limit_pct"
    if key in shape:
        cap = shape[key]
        if type(cap) not in (int, float) or not 0 <= cap <= 100 or not math.isfinite(cap):
            return f"invalid exported {key}"
    match receipt["state"]:
        case "unmeasured":
            return "missing required receipt" if key in shape else None
        case "invalid":
            return "malformed or repeated receipt"
        case "hidden":
            return "primary region is hidden"
        case "visible":
            first = receipt["first_row_y_px"]
            top, end = receipt["body_top_px"], receipt["body_end_px"]
            if not top <= first < end:
                return f"first row at {first}px is outside page body [{top}, {end})"
            if key in shape and (first - top) * 100 > shape[key] * (end - top):
                return f"first row exceeds exported {key}={shape[key]}"
            return None
        case _:
            return "unknown receipt state"


def required_content_findings(results: list[dict], policy: dict, surface: str,
                              *, full_batch: bool) -> list[str]:
    """Enforce declared scenes, never use a page-wide default for other modes."""
    if (not isinstance(policy, dict)
            or policy.get("first_row_upper_bound") != "page_body_end_exclusive"
            or not isinstance(policy.get("scenarios"), dict)
            or not isinstance(policy.get("page"), str) or not policy["page"]):
        return ["missing or invalid primary_content contract"]
    required = policy["scenarios"].get(surface)
    if (not isinstance(required, list) or not required
            or not all(isinstance(name, str) and name for name in required)
            or len(set(required)) != len(required)):
        return [f"{surface}: invalid primary_content scenarios"]
    frames = {entry["scenario"]: entry for entry in results}
    problems = []
    for name in required:
        frame = frames.get(name)
        if frame is None:
            if full_batch:
                problems.append(f"{name}: missing primary-content frame")
            continue
        if frame.get("page") != policy["page"]:
            problems.append(f"{name}: unexpected primary-content page")
        # Other states and geometry are checked in page_shape_findings.
        if frame.get("content_visible", {}).get("state") in (None, "unmeasured"):
            problems.append(f"{name}: content_visible: missing required receipt")
    return problems
