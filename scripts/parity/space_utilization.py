#!/usr/bin/env python3
"""Judge: the space utilization of a published capture batch.

`docs/SPACE_UTILIZATION_STANDARD.md` owns the rules; this module is the only
measurement that decides them. The standard is a ratio, so the verdict comes
from the real pixels of a published receipt batch, never from a code read.
`--surface` picks whose batch is judged; every surface is measured against the
same exported contract, so the verdict is the surface's pixels either way.

How a frame is measured
-----------------------
* The box is the **page body**, not the window. The shell's own reserved page
  air (8u above, 72u below on the desktop tier) is adjudicated breathing room
  and sits OUTSIDE the box, so it is never counted as waste.
* The page ground is sampled from the page's own left margin strip - never
  from the most common colour inside the body. A frame-filling list card is
  the majority colour of its own page, and letting it be the reference would
  call the ground around it "content" and the empty card "ground".
* `tail` is the ground below the last substantial content run.
* `band` is the largest ground run strictly between two content runs, i.e.
  the dead band a page pays inside its own span.
* `unused` is the worse of the two: one number per frame, one limit per tier.
* The desktop rail is judged on its own axis against the FlClash desktop
  reference: the sidebar is navigation only. `chrome_band` is the share of
  rail height spent on non-navigation blocks (status card, brand, version),
  `void` is the largest ground run inside the nav stack, and `nav_tail_pct` is
  the ground below its last destination band. The reference itself keeps a
  trailing breathing room; that ground is legal only within the exported cap.
  A full-width selected row is legitimate breathing room, NOT dead width:
  measuring a "pill tail" was a category error and has been retired.

Modes
-----
    --surface           which surface's published batch to judge (default slint)
    --report            print the distribution and the worst frames
    --enforce           fail on any frame over its tier limit that is not
                        registered in the debt inventory
    --json              machine-readable measurement
    --update-debt       rewrite the inventory from the current measurement
                        (only ever a shrink: new debt is refused)
"""

from __future__ import annotations

import argparse
import contextlib
import csv
import io
import json
import pathlib
import re
import statistics
import subprocess
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "parity"))
from content_visibility import read_content, required_content_findings, visibility_error
from matrix_size import archived_scenario_count, matrix_scenario_count
from surface_catalogue import PRODUCT_LINE, SURFACES

sys.path.insert(0, str(ROOT / "scripts" / "quality"))
import structure_gate_ownership

CAPTURES = ROOT / ".evidence/captures/slint"
METADATA = "capture-metadata.txt"
DEBT_FILE = ROOT / "scripts/quality/space_utilization_debt.json"

# Which surface's published batch this judge measures. Each surface keeps its
# own capture root and its own debt inventory: the two matrices reuse scenario
# names (`app-routing-policy-editor-standard` exists on both), and the debt's
# `frames` dict is keyed by scenario name, so a single inventory would let an
# Iced frame inherit the Slint frame's registered debt for the same name. The
# default stays `slint`, the surface this judge was written for, so a caller
# that passes no flag - `check-structure.sh` is one - measures exactly the
# pixels it measured before.
SURFACE_SLINT = "slint"
SURFACE_ICED = "iced"
SURFACE_BEVY = "bevy"
CAPTURES_ROOT = {
    SURFACE_SLINT: CAPTURES,
    SURFACE_ICED: ROOT / ".evidence/captures/iced",
    SURFACE_BEVY: ROOT / ".evidence/captures/bevy",
}
DEBT_FILE_BY_SURFACE = {
    SURFACE_SLINT: DEBT_FILE,
    SURFACE_ICED: ROOT / "scripts/quality/space_utilization_debt_iced.json",
    SURFACE_BEVY: ROOT / "scripts/quality/space_utilization_debt_bevy.json",
}


def scenario_count(surface: str, root: pathlib.Path | None = None) -> int:
    if surface in SURFACES:
        return matrix_scenario_count(surface, root)
    return archived_scenario_count(surface, root)


def surface_captures(surface: str) -> pathlib.Path:
    """The published batch root a surface's frames live under."""
    return CAPTURES_ROOT[surface]


def surface_debt(surface: str) -> pathlib.Path:
    """The debt inventory that belongs to one surface's own frames.

    Not shared: `frames` is keyed by scenario name and the two matrices reuse
    names, so one inventory would register Iced's debt under Slint's keys.
    """
    return DEBT_FILE_BY_SURFACE[surface]


PAGE_STRUCTURE_FILE = ROOT / "crates/infiltrator-contract/assets/page-structure.json"
WINDOW_CHROME_FILE = ROOT / "crates/infiltrator-contract/src/window_chrome.rs"

# The contract's own limits, mirrored here only so a planted self-test can
# assert the judge read the exported table rather than a local number.
FRAMED_LIMIT = 4.0
CONTENT_LIMIT = 82.0

# An unjudged pixel leg is not a passed pixel leg. `0` stays reserved for a
# verdict that actually measured a published full-matrix batch. The number the
# gate reads as "skipped" belongs to the gate protocol, so it is imported from
# its single owner instead of being re-typed here.
SKIP_EXIT_CODE = structure_gate_ownership.SKIP_EXIT_CODE


def export_is_built() -> bool:
    """Whether the exporter that owns the ladder exists in this checkout.

    Its absence is not staleness: a workflow that runs the guards without ever
    compiling cannot have built it, and calling that a failure would keep the
    gate permanently red while hiding the drift the check is for.
    """
    return (ROOT / "target/debug/export_page_structure").is_file()

# The chrome line one frame carries, and where the shell writes it.
#
# The judge keeps NO chrome geometry of its own. Page margin, shell air, the
# reserved navigation column and the end of the painted navigation stack all
# travel with the frame, published by the shell that drew them
# (`infiltrator_contract::shell_receipt`) and read back here per frame. A
# mirrored constant would be a second answer to "what box did this pixel come
# from": change a padding, a skin or a zoom and the judge would measure a box
# no surface painted - or accuse the real one of waste it never had.
CHROME_FILE = "marker.log"
CHROME_PREFIX = "CAPTURE_CHROME"

# The chrome vocabulary a planted export must carry, kept in step with the
# contract by `test_ladder_and_chrome_keys_agree` below.
CHROME_KEYS_FOR_TEST = [
    "nav_form", "nav_column_px", "nav_stack_bottom_px", "nav_content_offset_px",
    "page_margin_px", "shell_top_air_px", "shell_bottom_air_px", "dock_band_px",
    "scale_percent",
    "sidebar_expansion", "touch_surface", "sidebar_toggle_px",
]

NAV_TAIL_LIMITS_FOR_TEST = {
    "stack_bottom_px": 579,
    "headroom_pct": 2.76,
    "bands": [
        {"id": "short", "min_height_px": 0, "max_height_px": 600,
         "limit_pct": 18.0},
        {"id": "medium", "min_height_px": 600, "max_height_px": 900,
         "limit_pct": 50.0},
        {"id": "tall", "min_height_px": 900, "max_height_px": 1200,
         "limit_pct": 60.0},
        {"id": "reference", "min_height_px": 1200, "max_height_px": None,
         "limit_pct": 73.0},
    ],
}

ROW_INK_FRACTION = 0.04
MIN_CONTENT_RUN = 3
GROUND_DELTA = 18

# A band that paints right up to the edge of the navigation column AND keeps the
# same colour past it cannot be the sidebar's own chrome: a surface that owns a
# column does not paint outside it. Window overlays do - the title bar spans the
# whole window, a notice banner is centred on it and overhangs the rail, a modal
# scrim covers everything - and none of them is the rail spending its height on
# a second content block. The test is geometric instead of a remembered list of
# widget names: sample one row just inside the edge and the same row just outside
# it, and call the band an overlay when most of its rows are ink on the inside
# *and* the same colour over the boundary. A block parked under the nav stack
# does not pass: either it stops short of the edge (no ink there) or it ends at
# the edge in a different colour than the page ground beside it.
EDGE_SAMPLE_PX = 3
EDGE_CONTINUITY_DELTA = 8
EDGE_CONTINUOUS_FRACTION = 0.5


def ladder() -> list[dict]:
    """The exported viewport ladder, smallest tier first.

    The contract owns the boundaries, the navigation form and the fallback
    limit; this reads them. An empty ladder is a bug, not a default: the
    judge that invents its own boundaries is exactly the defect the exported
    ladder exists to prevent, so `ladder_problems()` reports it.
    """
    if not PAGE_STRUCTURE_FILE.is_file():
        return []
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    return list(document.get("tiers", []))


def ladder_problems() -> list[str]:
    """Why the exported ladder cannot judge a frame, if it cannot."""
    tiers = ladder()
    if not tiers:
        return ["page-structure.json carries no viewport ladder; "
                "rerun export_page_structure"]
    problems: list[str] = []
    if not chrome_keys():
        problems.append(
            "page-structure.json carries no chrome vocabulary; the frames' "
            "CAPTURE_CHROME lines cannot be checked against a declared key list")
    if any("nav_leading_limit_px" not in entry for entry in tiers):
        # The leading budget travels with the ladder that owns the column, so
        # an export predating SPACEUTIL-010 cannot judge the axis at all: the
        # judge refuses rather than comparing against a remembered number.
        problems.append(
            "the exported ladder carries no nav_leading_limit_px; "
            "rerun export_page_structure")
    if not navigation_limits():
        problems.append(
            "page-structure.json carries no navigation_limits; "
            "rerun export_page_structure")
    problems.extend(nav_tail_band_problems())
    for entry in tiers:
        limit = entry.get("nav_leading_limit_px")
        labelled = bool(entry.get("labelled_sidebar"))
        if (limit is None) or ((limit > 0) != labelled):
            problems.append(
                f"the exported {entry['id']} tier budgets {limit}px of leading "
                f"while its labelled_sidebar is {labelled}")
    if tiers[0]["min_width_px"] != 0:
        problems.append("the exported ladder's smallest tier does not start at 0")
    if tiers[-1]["max_width_px"] is not None:
        problems.append("the exported ladder's widest tier carries an upper bound")
    for pair in zip(tiers, tiers[1:]):
        if pair[0]["max_width_px"] != pair[1]["min_width_px"]:
            problems.append(
                f"the exported ladder leaves widths between {pair[0]['max_width_px']} "
                f"and {pair[1]['min_width_px']} in no tier"
            )
    return problems


def tier(width: int) -> str:
    """The id of the tier a frame width belongs to, from the exported ladder."""
    for entry in ladder():
        upper = entry["max_width_px"]
        if upper is None or width < upper:
            return entry["id"]
    return ladder()[-1]["id"]


def tier_fact(name: str) -> dict:
    for entry in ladder():
        if entry["id"] == name:
            return entry
    raise KeyError(f"{name} is not a tier of the exported ladder")


def sidebar_variants() -> list[dict]:
    """The closed variant table the shared resolver exported."""
    if not PAGE_STRUCTURE_FILE.is_file():
        return []
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    return list(document.get("sidebar_variants", []))


def sidebar_variant(chrome: dict, tier_name: str) -> dict | None:
    """The one legal chrome for this frame's preference, tier and surface kind."""
    preference = str(chrome.get("sidebar_expansion", ""))
    touch_value = chrome.get("touch_surface")
    if touch_value not in (0, 1, "0", "1"):
        return None
    touch = bool(int(touch_value))
    for entry in sidebar_variants():
        if (entry.get("preference") == preference
                and entry.get("tier") == tier_name
                and bool(entry.get("touch_surface")) == touch):
            return entry
    return None


def painted_nav_column(width: int) -> int:
    """The navigation column a frame of this width actually paints.

    The exported ladder already answers this per tier: 0 where the shell mounts
    a bottom bar, 64 where it mounts the medium tier's icon rail (the form the
    contract chose and Slint now draws, closing SPACEUTIL-006), 240 and 280 for
    the labelled columns. The judge takes the number instead of deciding a
    second time which form a width gets, because a box that disagrees with the
    painted column measures page content as chrome, or chrome as page content.
    """
    return int(tier_fact(tier(width))["nav_column_px"])


def chrome_keys() -> list[str]:
    """The declared chrome vocabulary, from the contract's export.

    The writer in Rust, the Slint property that fills it and this reader all
    check one list. A key added on one side only is a refusal here, not a
    silently missing number there.
    """
    if not PAGE_STRUCTURE_FILE.is_file():
        return []
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    return list(document.get("chrome_keys", []))


def chrome_of(directory: pathlib.Path) -> dict | None:
    """The chrome the shell published for one frame.

    `None` means the frame did not describe itself, which is a finding, not a
    licence to fall back to remembered numbers.
    """
    marker = directory / CHROME_FILE
    if not marker.is_file():
        return None
    declared = chrome_keys()
    found: dict | None = None
    for line in marker.read_text(encoding="utf-8").splitlines():
        if not line.startswith(CHROME_PREFIX):
            continue
        values: dict[str, object] = {}
        for pair in line.split()[1:]:
            key, sep, value = pair.partition("=")
            if not sep or key not in declared or key in values:
                return None
            if key in ("nav_form", "sidebar_expansion"):
                values[key] = value
            elif key == "touch_surface":
                if value not in ("0", "1"):
                    return None
                values[key] = int(value)
            elif key == "sidebar_toggle_px":
                toggle_band = int(value)
                if not 0 <= toggle_band <= 120:
                    return None
                values[key] = toggle_band
            else:
                values[key] = int(value)
        if sorted(values) != sorted(declared):
            return None
        found = values
    return found


def nav_form(chrome: dict) -> str:
    """The typed navigation this frame's shell mounted."""
    return str(chrome["nav_form"])


def owns_nav_column(chrome: dict) -> bool:
    """Whether this frame's shell mounted a vertical navigation column.

    The rail axis judges the column whatever form it takes, so the answer is
    the receipt's own column width, not the form name a caller remembers:
    `nav_column_px` is the one fact both the icon rail and the labelled pane
    publish, and the contract pins it to a measured stack end.
    """
    return int(chrome["nav_column_px"]) > 0


def nav_stack_bottom_px(chrome: dict) -> int:
    """Where the shell measured its navigation stack ending, in page pixels."""
    return int(chrome["nav_stack_bottom_px"])


def nav_content_offset_px(chrome: dict) -> int:
    """The leading the shell gives away inside its column, in page pixels."""
    return int(chrome["nav_content_offset_px"])


def window_header_band_px() -> int:
    """The frameless window strip on the Linux capture host.

    The capture host is Linux (X11/Wayland), so the judge reads the
    Windows/Linux branch of the contract. macOS has its own contract constant
    and must never be used to judge a Linux frame.
    """
    source = WINDOW_CHROME_FILE.read_text(encoding="utf-8")
    resolver = re.search(
        r"pub const fn chrome_drag_strip_height_px\(self\) -> u32 "
        r"\{(?P<body>.*?)\n    \}",
        source,
        re.S,
    )
    if resolver is None:
        raise ValueError("window_chrome.rs has no chrome-strip resolver")
    linux_arm = re.search(
        r"Self::[^\n=]*\bSelf::Linux\b[^\n=]*=>\s*\{?\s*([A-Z][A-Z0-9_]+)",
        resolver.group("body"))
    if linux_arm is None:
        raise ValueError("window_chrome.rs has no Linux chrome-strip arm")
    symbol = linux_arm.group(1)
    constant = re.search(
        rf"\b{re.escape(symbol)}\s*:\s*u32\s*=\s*(\d+)\s*;",
        source)
    if constant is None:
        raise ValueError(f"window_chrome.rs does not publish {symbol}")
    return int(constant.group(1))


def band_is_window_overlay(image: np.ndarray, ink: np.ndarray,
                           band: tuple[int, int], column: int) -> bool:
    """Whether a band is paint laid over the window rather than the column's own.

    Two conditions, both geometric. The band has to be ink AT the column's
    right edge - a block parked under the nav stack usually stops short of it,
    so ground at the edge alone says "this is the column's own content" - and
    the colour has to keep going past the edge, because a surface that owns the
    column does not paint outside it. A notice banner, a title bar and a modal
    scrim satisfy both: they are centred on or sized to the window and simply
    cross the rail on their way. Charging one to the rail would accuse the
    shell of chrome its sidebar never painted.
    """
    top, bottom = band
    height, width, _ = image.shape
    inside_x = max(0, column - EDGE_SAMPLE_PX)
    outside_x = min(width - 1, column + EDGE_SAMPLE_PX)
    inside = image[top:bottom + 1, inside_x].astype(int)
    outside = image[top:bottom + 1, outside_x].astype(int)
    continuous = (np.abs(inside - outside).sum(axis=1) <= EDGE_CONTINUITY_DELTA * 3)
    reaches_edge = ink[top:bottom + 1, inside_x]
    return bool((continuous & reaches_edge).mean() >= EDGE_CONTINUOUS_FRACTION)


def painted_nav_leading(image: np.ndarray, chrome: dict) -> int | None:
    """Where the first navigation glyph actually starts inside the column.

    A receipt that states a leading is a claim about pixels, so the judge
    reads the pixels too. Strong ink (well above the 8% selected wash) in a
    tall band is a glyph or a label; the 3u indicator at x0 is skipped, and
    the first such band above the measured stack end answers. None means the
    frame owns a column but painted no navigation in it, which the finding
    reports rather than judging by a remembered offset.

    The window's title bar crosses the column above the nav stack and carries
    its own product label at a different x. It is a window overlay, not the
    pane's first glyph: its ground continues unchanged past the column edge,
    while a navigation row's pane ground stops there and the page body begins.
    That is the same geometric test `rail_of` uses to keep a toast out of the
    chrome band, so the judge remembers no title-bar height at all.

    A desktop frame may also mount one collapse/expand affordance above the
    destinations. Its band is a typed shell fact, not a remembered row height:
    the judge starts below `sidebar_toggle_px`, so the affordance's own inset
    cannot be misread as the labelled rows' leading.

    When that band is declared, everything between it and the stack end IS the
    destination list - a typed fact, not a colour guess - so the geometric
    overlay test is skipped there. It has to be: in the dark and amoled skins
    the rail ground and the page body are the same colour, which made every
    navigation row look like a window overlay and left fifteen real frames
    unjudgeable. Columns that declare no band keep the geometric test, which is
    the only thing standing between them and the title bar's own label.
    """
    height, _, _ = image.shape
    column = int(chrome["nav_column_px"])
    bottom = nav_stack_bottom_px(chrome)
    toggle_band = int(chrome.get("sidebar_toggle_px", 0))
    if column <= 0 or bottom <= 0:
        return None
    limit = min(bottom, height)
    strip = image[:limit, 0:column].astype(int)
    ground = np.median(image[height // 2, 4:10].reshape(-1, 3), axis=0)
    ink = np.abs(strip - ground).max(axis=2) > 45
    rows = ink.mean(axis=1) > 0.003
    rows[:min(toggle_band, limit)] = False
    typed_stack = toggle_band > 0
    outside_x = min(image.shape[1] - 1, column + EDGE_SAMPLE_PX)
    inside_x = max(0, column - EDGE_SAMPLE_PX)
    for first, last in runs(rows):
        if last - first + 1 < 8:
            continue
        if not typed_stack:
            inside = image[first:last + 1, inside_x].astype(int)
            outside = image[first:last + 1, outside_x].astype(int)
            continues = np.abs(inside - outside).sum(axis=1) <= EDGE_CONTINUITY_DELTA * 3
            if continues.mean() >= EDGE_CONTINUOUS_FRACTION:
                # A window overlay (title bar, notice banner, scrim): it crosses
                # the column with the same colour on both sides of the edge.
                continue
        columns = np.where(ink[first:last + 1, 4:column].max(axis=0))[0]
        if len(columns):
            return int(columns.min()) + 4
    return None


def leading_findings(results: list[dict]) -> list[str]:
    """The declared leading and the painted leading are the same fact.

    `chrome_findings` holds the declared value to the exported budget; this
    leg holds it to the pixels. A frame that claims 8px while painting its
    glyphs at 32px would pass the budget and still waste the column's left
    edge - exactly the SPACEUTIL-010 defect the budget alone cannot see. An
    icon rail centres its glyphs rather than indenting them, so only labelled
    columns are measured here.
    """
    found: list[str] = []
    for entry in results:
        chrome = entry.get("chrome")
        variant = sidebar_variant(chrome, entry["tier"]) if chrome else None
        if chrome is None or variant is None or not bool(variant.get("labelled_sidebar")):
            continue
        declared = nav_content_offset_px(chrome)
        painted = entry.get("painted_nav_leading_px")
        if painted is None:
            found.append(
                f"{entry['scenario']}: the labelled column states a {declared}px leading "
                "but paints no navigation glyph, so the pixels cannot confirm it"
            )
        elif abs(painted - declared) > 4:
            found.append(
                f"{entry['scenario']}: the receipt states a {declared}px leading while "
                f"the first glyph starts at x{painted} - the declared and painted "
                "leading are one fact, not two"
            )
    return found


def fallback_limit_pct(name: str) -> float:
    """The exported per-tier fallback, used only for a page with no shape."""
    return float(tier_fact(name)["fallback_ground_limit_pct"])


def page_margin_px(chrome: dict) -> int:
    return int(chrome["page_margin_px"])


def shell_top_air_px(chrome: dict) -> int:
    return int(chrome["shell_top_air_px"])


def shell_bottom_air_px(chrome: dict) -> int:
    return int(chrome["shell_bottom_air_px"])


def export_is_fresh() -> list[str]:
    """The exported page-shape table must match the contract that owns it.

    The judge reads the JSON instead of keeping numbers of its own, so the
    JSON is a build artefact of the contract: if it drifts, the judge would
    judge by limits nobody declared.
    """
    binary = ROOT / "target/debug/export_page_structure"
    if not binary.is_file():
        return ["page structure exporter is not built"]
    temporary = ROOT / "target/page-structure-check.json"
    result = subprocess.run([str(binary), str(temporary)], cwd=ROOT,
                            capture_output=True, text=True, check=False)
    if result.returncode:
        return ["page structure exporter failed: " + result.stderr.strip()]
    if not PAGE_STRUCTURE_FILE.is_file():
        return ["page-structure.json is missing"]
    if temporary.read_text(encoding="utf-8") != PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"):
        return ["page-structure.json is stale; rerun export_page_structure"]
    return ladder_problems()


def page_structures() -> dict[str, dict]:
    """The exported page-shape table, keyed by capture page slug.

    The table comes from the contract: a slug's shape is a typed fact, not a
    guess the judge makes from a scenario name.
    """
    if not PAGE_STRUCTURE_FILE.is_file():
        return {}
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    return {entry["slug"]: entry for entry in document.get("slugs", [])}


def page_padding_px() -> int | None:
    """The exported page gutter, or None when the export predates it.

    `SPACEUTIL-018` exists because this one number was four different numbers:
    Slint's desktop paid 30u while its own compact page paid 16u, Iced ramped
    16/24/40/48 by tier and Bevy drew 12px. The reference keeps 16dp on every
    page at every width, so the contract exports it once - as a top-level fact,
    deliberately *not* a tier field, because a surface that can ask for "the
    padding of my tier" is a surface that will drift again.
    """
    if not PAGE_STRUCTURE_FILE.is_file():
        return None
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    padding = document.get("page_padding")
    if not isinstance(padding, dict) or "px" not in padding:
        return None
    return int(padding["px"])


def shell_bottom_air_limit_px() -> int | None:
    """The exported ceiling for the band the shell keeps below its page body.

    `SPACEUTIL-020` exists because that band was, until now, outside every
    judgement: the page body excludes it, so a surface could grow it without
    any frame ever being refused. The contract exports the reference band
    (20dp, measured on the tracked desktop scene) and the bounded headroom
    above it; this ceiling is what the judge refuses a frame for exceeding.
    """
    if not PAGE_STRUCTURE_FILE.is_file():
        return None
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    shell_air = document.get("shell_air")
    if not isinstance(shell_air, dict) or "bottom_limit_px" not in shell_air:
        return None
    return int(shell_air["bottom_limit_px"])


def shell_bottom_air_reference_px() -> int | None:
    """The exported band the reference itself keeps below its last row."""
    if not PAGE_STRUCTURE_FILE.is_file():
        return None
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    shell_air = document.get("shell_air")
    if not isinstance(shell_air, dict) or "bottom_reference_px" not in shell_air:
        return None
    return int(shell_air["bottom_reference_px"])


def navigation_limits() -> dict[str, float]:
    """The exported navigation-column caps; no private copy in the judge.

    The contract owns both numbers. An export that predates them, or that
    drops one, cannot judge the rail at all rather than silently judging by
    a remembered number.
    """
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    limits = document.get("navigation_limits")
    if not isinstance(limits, dict):
        return {}
    keys = ("chrome_band_limit_pct", "void_limit_pct", "nav_tail_ground_limit_pct")
    if any(key not in limits for key in keys):
        return {}
    return {key: float(limits[key]) for key in keys}


def nav_tail_bands() -> list[dict]:
    """The exported trailing-ground caps, one half-open height band each."""
    document = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8"))
    limits = document.get("navigation_limits")
    if not isinstance(limits, dict):
        return []
    table = limits.get("nav_tail_limits")
    if not isinstance(table, dict):
        return []
    bands = table.get("bands")
    if not isinstance(bands, list) or not bands:
        return []
    return bands


def nav_tail_band_problems() -> list[str]:
    """Refuse a height ladder that leaves a window with no typed cap."""
    bands = nav_tail_bands()
    if not bands:
        return ["page-structure.json carries no nav_tail_limits height bands; "
                "rerun export_page_structure"]
    problems: list[str] = []
    keys = ("id", "min_height_px", "max_height_px", "limit_pct")
    for index, band in enumerate(bands):
        if not isinstance(band, dict) or any(key not in band for key in keys):
            problems.append(f"the exported nav-tail band {index} is malformed")
            continue
        minimum = band["min_height_px"]
        maximum = band["max_height_px"]
        limit = band["limit_pct"]
        if (not isinstance(minimum, int) or isinstance(minimum, bool)
                or minimum < 0
                or (maximum is not None
                    and (not isinstance(maximum, int)
                         or isinstance(maximum, bool)
                         or maximum <= minimum))
                or not isinstance(limit, (int, float))
                or isinstance(limit, bool)
                or not 0 <= limit <= 100):
            problems.append(
                f"the exported nav-tail band {band['id']} has an invalid "
                "height interval or limit")
            continue
        if index and bands[index - 1].get("max_height_px") != minimum:
            problems.append(
                "the exported nav-tail bands leave heights between "
                f"{bands[index - 1].get('max_height_px')} and {minimum} in no band")
        if index and float(bands[index - 1].get("limit_pct", 0)) > float(limit):
            problems.append(
                f"the exported nav-tail band {band['id']} is tighter than "
                "the shorter window band; taller windows may not lower the cap")
    if isinstance(bands[0], dict) and bands[0].get("min_height_px") != 0:
        problems.append("the exported nav-tail height ladder does not start at 0")
    if (isinstance(bands[-1], dict)
            and bands[-1].get("max_height_px") is not None):
        problems.append("the exported nav-tail height ladder's tallest band "
                        "carries an upper bound")
    return problems


def nav_tail_limit(height_px: int) -> float:
    """The contract's cap for one frame's real window height."""
    for band in nav_tail_bands():
        upper = band["max_height_px"]
        if height_px >= band["min_height_px"] and (upper is None or height_px < upper):
            return float(band["limit_pct"])
    raise ValueError(f"no exported nav-tail band owns height {height_px}")


def scenario_pages(run: pathlib.Path) -> dict[str, str]:
    """The capture page slug of every scenario in a published batch."""
    manifest = run / "capture-manifest.tsv"
    if not manifest.is_file():
        return {}
    pages: dict[str, str] = {}
    with manifest.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        for row in reader:
            pages[row["scenario"]] = row.get("page", "")
    return pages


def limit_for(scenario: str, tier_name: str, structures: dict[str, dict],
              slug: str = "") -> float:
    """The ground limit for one frame, from its page shape when known.

    The slug is the capture page the frame renders; the shape and the limit
    come from the contract's exported table.
    """
    if slug:
        entry = structures.get(slug)
        if entry is not None:
            return float(entry["ground_limit_pct"])
    return fallback_limit_pct(tier_name)


def content_box(width: int, height: int, chrome: dict):
    """(ground_x0, ground_x1, content_x0, content_x1, y0, y1).

    The box is the page body: the navigation column this frame reserved, then
    the page margin its chrome paints outside the body, then the shell air it
    keeps above and below. Every one of those numbers is the frame's own, read
    out of the receipt the shell wrote, which is what makes the measured box
    equal the painted box by construction instead of by agreement.

    Navigation is taken off the box on both axes. The labelled column is the
    horizontal one, and a phone's bottom bar is the same fact rotated: the
    shell's own column reserves `dock_band_px` of its height for the bar, so
    that band sits outside the page body exactly as the rail sits outside it
    horizontally. Without this the bar's own glyphs are the last "content" a
    phone page has, every honest page tail is relabelled an interior band, and
    the rows a bar reserved are billed to the page that never used them.
    """
    left = int(chrome["nav_column_px"])
    margin = page_margin_px(chrome)
    return (left + 2, left + margin - 2, left + margin, width - 6,
            shell_top_air_px(chrome),
            height - 1 - shell_bottom_air_px(chrome) - int(chrome["dock_band_px"]))


def runs(mask: np.ndarray) -> list[tuple[int, int]]:
    """Contiguous True runs of a boolean mask as (first, last) pairs."""
    found: list[tuple[int, int]] = []
    start: int | None = None
    for index, value in enumerate(mask):
        if value and start is None:
            start = index
        elif not value and start is not None:
            found.append((start, index - 1))
            start = None
    if start is not None:
        found.append((start, len(mask) - 1))
    return found


def row_usage(image: np.ndarray, chrome: dict) -> np.ndarray:
    """Per-row fraction of the page body that is not page ground."""
    height, width, _ = image.shape
    ground_x0, ground_x1, x0, x1, y0, y1 = content_box(width, height, chrome)
    strip = image[y0:y1, ground_x0:ground_x1].astype(int)
    ground = np.median(strip.reshape(-1, 3), axis=0)
    band = image[y0:y1, x0:x1].astype(int)
    return (np.abs(band - ground).sum(axis=2) > GROUND_DELTA).mean(axis=1)


def vertical(rows: np.ndarray) -> dict:
    total = len(rows)
    used = rows > ROW_INK_FRACTION
    content = [run for run in runs(used) if run[1] - run[0] + 1 >= MIN_CONTENT_RUN]
    if not content:
        return dict(box_height=total, tail_pct=100.0, band_pct=0.0)
    first, last = content[0][0], content[-1][1]
    tail = total - 1 - last
    inside = [run for run in runs(~used) if run[0] > first and run[1] < last]
    band = max((run[1] - run[0] + 1 for run in inside), default=0)
    return dict(box_height=total,
                tail_pct=round(tail / total * 100, 1),
                band_pct=round(band / total * 100, 1))


def rail_of(image: np.ndarray, chrome: dict) -> dict | None:
    """The labelled sidebar's own utilization, or None where there is none.

    The reference sidebar is navigation only: the selected row is a full-width
    wash plus a narrow indicator, and the empty right side is breathing room.
    What IS waste is a second content block (a status card, brand tile or
    version line) living in the rail below the nav stack - those facts already
    have a single owner in the title bar and the dashboard.

    The line the stack ends at is the receipt's measured `nav_stack_bottom_px`,
    which the sidebar took from the last destination row's own geometry, so a
    pane whose rows reach further down a short window is not mistaken for a
    chrome card. Bands above that line are navigation by definition; bands
    below it are chrome unless they paint straight across the column edge - the
    title bar, a notice banner and a modal scrim are window overlays that
    happen to cross the rail, not blocks the rail spent its height on.

    `void` is the longest ground run INSIDE the typed destination interval,
    from the contract's mounted title-bar band to the receipt's stack end.
    Measuring gaps between every ink band instead charges a title bar, toast,
    drawer or full-width selected wash as if it were a destination row: a
    window overlay crossing the rail would invent a dead band, and deleting
    such a band by colour would invent 16% voids in dark and amoled skins.
    The shell already publishes both ends of the stack, so the judge needs no
    second, colour-derived answer to where destinations live.

    A ground run touching either end of that interval is still dead space the
    stack claims but does not use. Excluding it let a pane paint one glyph near
    the stack bottom and report `void` 0% while the destination interval began
    with a window-sized empty band; the same erasure let a last row followed by
    a long ground run hide behind the receipt's stack end. Both edges therefore
    count, without adding a fourth cap or a private headroom number.
    """
    height, width, _ = image.shape
    column = int(chrome["nav_column_px"])
    bottom = nav_stack_bottom_px(chrome)
    if column == 0 or bottom <= 0:
        return None
    strip = image[:, 0:column].astype(int)
    ground = np.median(strip[height // 2, 4:10].reshape(-1, 3), axis=0)
    ink = np.abs(strip - ground).sum(axis=2) > 14
    row_ink = ink.mean(axis=1) > 0.01
    bands = runs(row_ink)
    if not bands:
        return None
    stack_first = window_header_band_px()
    stack_last = min(bottom, height) - 1
    ground_runs = runs(~row_ink[stack_first:stack_last + 1])
    voids = [last - first + 1 for first, last in ground_runs]
    navigation = [band for band in bands if band[0] < bottom]
    nav_tail = 0.0
    if navigation:
        last = max(band[1] for band in navigation)
        nav_tail = round(max(0, height - 1 - last) / height * 100, 1)
    # Navigation is every band above the measured stack end; below it, only a
    # band that stays inside the column is the rail's own chrome.
    chrome_band = 0.0
    below = [band for band in bands
             if band[0] >= bottom and not band_is_window_overlay(image, ink, band, column)]
    if below:
        chrome_band = round(
            (max(band[1] for band in below) - min(band[0] for band in below) + 1)
            / height * 100, 1)
    return dict(void_pct=round(max(voids, default=0) / height * 100, 1),
                chrome_band_pct=chrome_band,
                nav_tail_pct=nav_tail)


def measure(run: pathlib.Path) -> list[dict]:
    out: list[dict] = []
    pages = scenario_pages(run)
    for scenario in sorted(p for p in run.iterdir() if p.is_dir()):
        image_path = scenario / "image.png"
        if not image_path.exists():
            continue
        image = np.asarray(Image.open(image_path).convert("RGB"))
        chrome = chrome_of(scenario)
        entry = dict(scenario=scenario.name,
                     page=pages.get(scenario.name, ""),
                     tier=tier(image.shape[1]),
                     size=f"{image.shape[1]}x{image.shape[0]}",
                     height_px=image.shape[0],
                     chrome=chrome)
        if chrome is None:
            # No self-description, no box, no verdict: `chrome_findings`
            # reports the frame instead of the judge inventing a box for it.
            out.append(entry)
            continue
        top, end = content_box(image.shape[1], image.shape[0], chrome)[-2:]
        entry["content_visible"] = read_content(scenario / CHROME_FILE, top, end)
        split = vertical(row_usage(image, chrome))
        entry.update(tail_pct=split["tail_pct"],
                     band_pct=split["band_pct"],
                     unused_pct=round(max(split["tail_pct"], split["band_pct"]), 1))
        rail_info = rail_of(image, chrome)
        if rail_info:
            entry.update(rail_info)
        variant = sidebar_variant(chrome, entry["tier"]) if chrome else None
        if variant is not None and bool(variant.get("labelled_sidebar")):
            painted = painted_nav_leading(image, chrome)
            entry["painted_nav_leading_px"] = painted
        out.append(entry)
    return out


def published_run(captures: pathlib.Path = CAPTURES, surface: str | None = None,
                  required: int | None = None,
                  root: pathlib.Path | None = None) -> pathlib.Path | None:
    """The newest run that published every scenario the matrix declares.

    Two earlier versions of this rule were both wrong in ways that were live:

      * it compared the run's **declared** `scenario_count`, which the capture
        script writes before the first frame. Measured in `.evidence/captures/
        slint/`: four interrupted runs still declare their full matrix while
        their manifests finished 23, 72, 197 and 0 rows. A reproduction with an
        intact 211-row publication plus a newer run that declared 211 and
        finished 1 made this function choose the 1-row run.
      * it derived the requirement as the **largest count ever published** by
        any run directory, so the evidence of one dead batch redefined what a
        full matrix is for every later batch, and growing the matrix silently
        invalidated all of it.

    The canonical matrix is the only thing that knows how many scenarios a full
    batch owes, and a run's own manifest is the only thing that says what it
    delivered. Both are read here; the declared count is no longer trusted.
    """
    if required is None:
        if surface is None:
            surface = _surface_of_captures(captures)
            if surface is None:
                return None
        required = scenario_count(surface, root or ROOT)
    candidates = []
    for run in captures.iterdir() if captures.is_dir() else []:
        if not run.is_dir():
            continue
        if published_scenario_count(run) < required:
            continue
        candidates.append((run.name, run))
    return max(candidates)[1] if candidates else None


def _surface_of_captures(captures: pathlib.Path) -> str | None:
    """Which surface a capture root belongs to, or None when nothing owns it."""
    for name, root in CAPTURES_ROOT.items():
        if pathlib.Path(root) == pathlib.Path(captures):
            return name
    return None


def published_scenario_count(run: pathlib.Path) -> int:
    """Rows this run actually published as `ok`; a missing manifest is zero."""
    manifest = run / "capture-manifest.tsv"
    if not manifest.is_file():
        return 0
    try:
        rows = csv.DictReader(manifest.read_text(encoding="utf-8").splitlines(),
                              delimiter="\t")
    except OSError:
        return 0
    return sum(1 for row in rows if row.get("status") == "ok")


def read_debt(path: pathlib.Path = DEBT_FILE) -> dict:
    if not path.is_file():
        return {"version": 1, "frames": {}, "rail": {}}
    document = json.loads(path.read_text(encoding="utf-8"))
    document.setdefault("version", 1)
    document.setdefault("frames", {})
    document.setdefault("rail", {})
    return document


def write_debt(document: dict, path: pathlib.Path = DEBT_FILE) -> None:
    path.write_text(json.dumps(document, indent=2, ensure_ascii=False, sort_keys=True) + "\n",
                    encoding="utf-8")


def debt_growth_findings(frames: dict[str, float], rail: dict[str, float],
                         debt: dict, first_baseline: bool = False) -> list[str]:
    """A debt update may remove or shrink entries, never add or grow them."""
    if first_baseline:
        return []
    previous_frames = debt["frames"]
    previous_rail = debt["rail"]
    found = [
        f"{name}: frame debt grew from {float(previous_frames.get(name, -1.0))}% to {value}%"
        for name, value in frames.items()
        if float(previous_frames.get(name, -1.0)) < value
    ]
    found.extend(
        f"rail {name} debt grew from {float(previous_rail.get(name, -1.0))}% to {value}%"
        for name, value in rail.items()
        if float(previous_rail.get(name, -1.0)) < value
    )
    return sorted(found)


def rail_debt_from_results(results: list[dict], limits: dict[str, float]) -> dict[str, float]:
    """Record only measured rail violations above the contract's caps."""
    columned = [entry for entry in results if "chrome_band_pct" in entry]
    if not columned:
        return {}
    debt: dict[str, float] = {}
    chrome = max(entry.get("chrome_band_pct", 0.0) for entry in columned)
    void = max(entry.get("void_pct", 0.0) for entry in columned)
    if chrome > limits["chrome_band_limit_pct"]:
        debt["chrome_band_pct"] = chrome
    if void > limits["void_limit_pct"]:
        debt["void_pct"] = void
    tail = [
        (entry.get("nav_tail_pct", 0.0),
         nav_tail_limit(int(entry.get("height_px", 0))))
        for entry in columned
    ]
    tail = [(value, cap) for value, cap in tail if value > cap]
    if tail:
        debt["nav_tail_pct"] = max(value for value, _ in tail)
    return debt


def chrome_findings(results: list[dict]) -> list[str]:
    """Every frame must describe its own chrome, and agree with the ladder.

    Four refusals, all of the same kind: a frame that says nothing about its
    chrome cannot be measured, a frame whose numbers contradict the ladder
    measured a decision no contract made (the column the shell reserved against
    the column the tier owns), and a frame that reserved a bottom band while
    mounting a form with no bar is the exact defect SPACEUTIL-006 was written
    for. The fourth is SPACEUTIL-010: a labelled column states the leading it
    gives away, and the tier's exported budget - not a number this judge
    remembers - says how much of the column that may be. None of these are
    judged by remembered numbers.
    """
    found: list[str] = []
    for entry in results:
        chrome = entry.get("chrome")
        if chrome is None:
            found.append(
                f"{entry['scenario']}: the frame carries no {CHROME_PREFIX} line, so its "
                "measurement box would be a number the judge remembered instead of the "
                "chrome that painted these pixels"
            )
            continue
        fact = sidebar_variant(chrome, entry["tier"])
        if fact is None:
            found.append(
                f"{entry['scenario']}: the chrome states "
                f"sidebar_expansion={chrome.get('sidebar_expansion')!r} and "
                f"touch_surface={chrome.get('touch_surface')!r}, which belongs to no "
                f"exported {entry['tier']} sidebar variant"
            )
            continue
        form = nav_form(chrome)
        if int(chrome["nav_column_px"]) != int(fact["nav_column_px"]):
            found.append(
                f"{entry['scenario']}: the shell reserved {chrome['nav_column_px']}px of "
                f"navigation column but the {entry['tier']} variant owns "
                f"{fact['nav_column_px']}px"
            )
        if nav_form(chrome) != fact["nav_form"]:
            found.append(
                f"{entry['scenario']}: the shell mounted {nav_form(chrome)} while the "
                f"{entry['tier']} variant says {fact['nav_form']}"
            )
        gutter = page_padding_px()
        if gutter is None:
            found.append(
                "page-structure.json carries no page_padding; the judge cannot say "
                "what gutter a frame was told to keep"
            )
        elif int(chrome["page_margin_px"]) != gutter:
            # The measurement box depends on this number, so a frame that
            # painted a different gutter than the contract exports is not
            # describing a slightly wider margin - it is spending ground the
            # reference never spends, and every tail/band reading in this
            # frame was computed in the wrong room.
            found.append(
                f"{entry['scenario']}: the page body kept {chrome['page_margin_px']}px "
                f"of gutter while the contract exports {gutter}px for every tier"
            )
        toggle_band = int(chrome["sidebar_toggle_px"])
        if (toggle_band > 0) != bool(fact.get("toggle_available")):
            found.append(
                f"{entry['scenario']}: the shell publishes a {toggle_band}px toggle band "
                f"but the {entry['tier']} variant says "
                f"toggle_available={bool(fact.get('toggle_available'))}"
            )
        band = int(chrome["dock_band_px"])
        if (band > 0) != (nav_form(chrome) == "bottom_nav"):
            found.append(
                f"{entry['scenario']}: a {band}px dock band with form "
                f"{nav_form(chrome)} - a band belongs to a bar, not to a page density"
            )
        air_ceiling = shell_bottom_air_limit_px()
        if air_ceiling is None:
            found.append(
                "page-structure.json carries no shell_air; the judge cannot say how "
                "much air a frame was allowed to keep below its page body"
            )
        elif shell_bottom_air_px(chrome) > air_ceiling:
            # The band the shell keeps below the page body sits OUTSIDE the
            # measured box, so every tail and band reading in this frame was
            # computed in a room smaller than the window. A shell that keeps
            # more than the exported ceiling spends ground no frame can be
            # charged for, and the reference keeps 20dp on the tracked scene.
            found.append(
                f"{entry['scenario']}: the shell kept {shell_bottom_air_px(chrome)}px of "
                f"bottom air while the contract exports a {air_ceiling}px ceiling - the "
                "band sits outside the measured page body, so no frame would ever be "
                "charged for it"
            )
        bottom = int(chrome["nav_stack_bottom_px"])
        if (bottom > 0) != (int(chrome["nav_column_px"]) > 0):
            found.append(
                f"{entry['scenario']}: a {chrome['nav_column_px']}px navigation column "
                f"with a stack bottom of {bottom}px - the column and the stack end are "
                "one fact seen from two edges, and a receipt that states one without the "
                "other describes geometry it cannot account for"
            )
        offset = nav_content_offset_px(chrome)
        limit = int(fact.get("nav_leading_limit_px", 0))
        if bool(fact.get("labelled_sidebar")):
            if offset <= 0:
                found.append(
                    f"{entry['scenario']}: the {form} column labels its rows but states "
                    "no leading, so how much of the column it gives away before the "
                    "first glyph is unmeasured"
                )
            elif offset > limit:
                found.append(
                    f"{entry['scenario']}: the {form} column gives away {offset}px of "
                    f"leading inside its {fact['nav_column_px']}px column, but the variant "
                    f"budgets {limit}px - ground the column already paid for twice"
                )
        elif offset > 0:
            found.append(
                f"{entry['scenario']}: a {offset}px leading with form {form}, which "
                "centres its glyphs in the column instead of indenting them"
            )
        if int(chrome["scale_percent"]) != 100:
            found.append(
                f"{entry['scenario']}: painted at {chrome['scale_percent']}% page scale, so its "
                "chrome numbers are not the pixels being measured"
            )
    return found


def frame_findings(results: list[dict], debt: dict) -> list[str]:
    found: list[str] = []
    registered = debt["frames"]
    structures = page_structures()
    for entry in results:
        if "unused_pct" not in entry:
            # Not measured, therefore not judged here: `chrome_findings`
            # reports why such a frame has no box at all.
            continue
        limit = limit_for(entry["scenario"], entry["tier"], structures, entry.get("page", ""))
        if entry["unused_pct"] <= limit:
            continue
        allowed = registered.get(entry["scenario"])
        if allowed is None:
            found.append(
                f"{entry['scenario']}: unused {entry['unused_pct']}% of the page body "
                f"exceeds the {limit}% limit for its page shape and is not registered debt"
            )
            continue
        if entry["unused_pct"] > float(allowed):
            found.append(
                f"{entry['scenario']}: unused {entry['unused_pct']}% grew past its "
                f"registered debt {allowed}%; debt may only shrink"
            )
    for name in sorted(registered):
        if not any(entry["scenario"] == name for entry in results):
            found.append(f"{name}: registered debt for a scenario that is not in the batch")
    return found


def page_shape_findings(results: list[dict]) -> list[str]:
    """A frame whose manifest names a page shape the contract does not own.

    `limit_for` falls back to the tier limit when it cannot resolve the slug.
    That fallback is right for a frame that declares no shape at all - "no
    shape declared" is not "a shape nobody owns" - but a manifest `page` that
    names a slug outside the exported table leaves the judge measuring against
    a limit nobody declared: the frame says it is a `filter` page and the
    contract's table has never heard of `filter`. Reporting it here means a
    batch that renames or invents its pages cannot pass `--enforce` on the
    weaker tier fallback. An empty `page` is deliberately NOT reported.
    """
    structures = page_structures()
    found: list[str] = []
    for entry in results:
        slug = entry.get("page", "")
        if entry.get("chrome") is not None:
            receipt = entry.get("content_visible", {"state": "unmeasured"})
            reason = visibility_error(receipt, structures.get(slug, {}))
            if reason:
                found.append(f"{entry['scenario']}: content_visible: {reason}")
        if not slug or slug in structures:
            continue
        found.append(
            f"{entry['scenario']}: the manifest names page shape {slug!r}, which "
            "the contract's exported table does not own - the frame would be "
            "judged by a limit nobody declared"
        )
    return found


def rail_findings(results: list[dict], debt: dict) -> list[str]:
    """Judge the navigation column of every frame that owns one.

    Which frames own a column is decided by `rail_of`, i.e. by the exported
    ladder and the pixels, not by a width the judge remembers.
    """
    found: list[str] = []
    registered = debt["rail"]
    columned = [entry for entry in results if "chrome_band_pct" in entry]
    if not columned:
        return found
    limits = navigation_limits()
    if not limits:
        return ["page-structure.json carries no navigation_limits; "
                "rerun export_page_structure"]
    chrome_limit = limits["chrome_band_limit_pct"]
    void_limit = limits["void_limit_pct"]
    worst_chrome = max((entry.get("chrome_band_pct", 0.0) for entry in columned))
    worst_void = max((entry.get("void_pct", 0.0) for entry in columned))
    tail_breaches = [
        (entry["scenario"],
         entry.get("nav_tail_pct", 0.0),
         nav_tail_limit(int(entry.get("height_px", 0))))
        for entry in columned
        if entry.get("nav_tail_pct", 0.0)
        > nav_tail_limit(int(entry.get("height_px", 0)))
    ]
    allowed_chrome = float(registered.get("chrome_band_pct", 0.0))
    allowed_void = float(registered.get("void_pct", 0.0))
    allowed_nav_tail = float(registered.get("nav_tail_pct", 0.0))
    if worst_chrome > chrome_limit:
        if worst_chrome > allowed_chrome:
            found.append(
                f"rail: {worst_chrome}% of the rail height is non-navigation chrome, "
                f"over the {chrome_limit}% limit"
                + (f" and over its registered debt {allowed_chrome}%" if allowed_chrome else "")
            )
    if worst_void > void_limit:
        if worst_void > allowed_void:
            found.append(
                f"rail: the nav stack keeps a {worst_void}% void, over the "
                f"{void_limit}% limit"
                + (f" and over its registered debt {allowed_void}%" if allowed_void else "")
            )
    if tail_breaches:
        worst_nav_tail = max(value for _, value, _ in tail_breaches)
        if worst_nav_tail > allowed_nav_tail:
            scenario, _, cap = max(tail_breaches, key=lambda item: item[1])
            found.append(
                f"rail: {worst_nav_tail}% of the window is ground below the last "
                f"navigation band ({scenario}), over the {cap}% limit for its height"
                + (f" and over its registered debt {allowed_nav_tail}%" if allowed_nav_tail else "")
            )
    return found


def report(results: list[dict], surface: str = SURFACE_SLINT) -> None:
    print(f"=== surface: {surface} ===")
    for name in [entry["id"] for entry in ladder()]:
        group = [entry for entry in results if entry["tier"] == name]
        if not group:
            continue
        label = name
        group = [entry for entry in group if "unused_pct" in entry]
        if not group:
            continue
        values = [entry["unused_pct"] for entry in group]
        structures = page_structures()
        limits = {entry["scenario"]: limit_for(entry["scenario"], name, structures,
                                                entry.get("page", ""))
                  for entry in group}
        over = [entry for entry in group
                if entry["unused_pct"] > limits[entry["scenario"]]]
        print(f"\n=== {label} ({len(group)} frames, limit by page shape) "
              f"median {statistics.median(values):.1f}% p90 {sorted(values)[int(len(values)*0.9)]:.1f}% "
              f"max {max(values):.1f}% | over limit {len(over)} ===")
        for entry in sorted(over, key=lambda e: -e["unused_pct"])[:14]:
            print(f"  unused {entry['unused_pct']:5.1f}% (tail {entry['tail_pct']:5.1f} "
                  f"band {entry['band_pct']:5.1f}) limit {limits[entry['scenario']]:5.1f}% "
                  f" {entry['scenario']}")
    columned = [entry for entry in results if "chrome_band_pct" in entry]
    if columned:
        chrome = max(entry.get("chrome_band_pct", 0.0) for entry in columned)
        void = max(entry.get("void_pct", 0.0) for entry in columned)
        tail_worst = max(
            (entry.get("nav_tail_pct", 0.0) / nav_tail_limit(
                int(entry.get("height_px", 0))) * 100.0
             for entry in columned),
            default=0.0)
        limits = navigation_limits()
        print(f"\n=== rail: worst non-nav chrome {chrome}% "
              f"(limit {limits.get('chrome_band_limit_pct', 'missing')}%), "
              f"worst nav void {void}% "
              f"(limit {limits.get('void_limit_pct', 'missing')}%), "
              f"worst nav tail budget use {tail_worst:.1f}% "
              "(height-banded limits) ===")
    described = [entry for entry in results if entry.get("chrome")]
    print(f"\n=== chrome: {len(described)}/{len(results)} frames published their own "
          f"geometry; column "
          f"{sorted({int(entry['chrome']['nav_column_px']) for entry in described})}px, "
          f"margin {sorted({page_margin_px(entry['chrome']) for entry in described})}px, "
          f"band {sorted({int(entry['chrome']['dock_band_px']) for entry in described})}px ===")


# ---------------------------------------------------------------------------
# Self-test: the judge must be able to see the defect it claims to see.
# ---------------------------------------------------------------------------

GROUND = (225, 235, 217)
CARD = (248, 251, 245)
INK = (20, 25, 20)


def _canvas(width: int, height: int) -> np.ndarray:
    return np.zeros((height, width, 3), dtype=np.uint8)


def _fill(image: np.ndarray, y0: int, y1: int, x0: int, x1: int, colour: tuple) -> None:
    image[y0:y1, x0:x1] = colour


def _desktop_body() -> np.ndarray:
    """A 1180x780 desktop frame: rail, page ground, one full-width card."""
    column = painted_nav_column(1180)
    image = _canvas(1180, 780)
    _fill(image, 0, 780, 0, column, (241, 246, 237))
    _fill(image, 0, 780, column, 1180, GROUND)
    return image


def _desktop_body_dark() -> np.ndarray:
    """The same frame on a dark rail, so a luminance-cut judge cannot hide."""
    column = painted_nav_column(1180)
    image = _canvas(1180, 780)
    _fill(image, 0, 780, 0, column, (20, 23, 27))
    _fill(image, 0, 780, column, 1180, (11, 13, 16))
    return image


def _phone_body() -> np.ndarray:
    """A 400x800 phone frame: page ground on top, the bottom bar's band under it.

    The bar's band is the shell's own column, rotated: it reserves the rows,
    so the page body ends above it. The bar paints one glyph row of its own -
    ink a page never drew, and which must therefore never be read as page
    content.
    """
    image = _canvas(400, 800)
    _fill(image, 0, 800, 0, 400, GROUND)
    band = int(_chrome(400, 800)["dock_band_px"])
    _fill(image, 800 - band, 800, 0, 400, (241, 246, 237))
    _fill(image, 800 - band + 20, 800 - band + 40, 160, 240, INK)
    return image


def _labelled_nav(image: np.ndarray, first_x: int = 8) -> None:
    """Paint navigation glyphs starting at `first_x` in the labelled column.

    The planted frame states its leading in the receipt; this helper is the
    pixels that claim has to match, so a test can plant the two independently.
    """
    column = painted_nav_column(image.shape[1])
    band = window_header_band_px()
    _fill(image, band + 33, band + 46, first_x, min(first_x + 20, column), INK)
    for y in (band + 72, band + 120, band + 168, band + 216,
              band + 264, band + 312, band + 360, band + 408):
        _fill(image, y, y + 20, first_x, min(first_x + 20, column), INK)


def _chrome(width: int, height: int, **override) -> dict:
    """The chrome a planted frame of this size says it painted.

    The defaults are what the published Slint shell really draws at that width
    (b207: the page body starts under the mounted title-bar band, so the top
    air is the band plus the body's own air, and the stack end / toggle band
    are measured in the same window coordinates) -
    `chrome_findings` refuses a frame whose column, form, band or scale
    contradicts the exported ladder, so a test cannot plant a geometry the
    contract would reject without the planted frame saying so.
    """
    fact = tier_fact(tier(width))
    labelled = bool(fact["labelled_sidebar"])
    form = str(fact["nav_form"])
    # The gutter comes from the export, not from a remembered pair: a fixture
    # that planted 30 here would have been a frame the new leg must reject, and
    # the planted legs would then be proving the fixture rather than the rule.
    gutter = page_padding_px()
    air = shell_bottom_air_reference_px()
    band = window_header_band_px()
    # The band is the one fact the fixture must not remember. A desktop rail
    # starts its navigation at the mounted band; the labelled pane adds its
    # own 8u page breath. The measured stack end and toggle band move with it.
    shell_top_air = band + (8 if labelled else 0)
    nav_stack_bottom = band + (446 if labelled else 398)
    sidebar_toggle = band + 66 if labelled and form != "bottom_nav" else 0
    chrome = {
        "nav_form": form,
        "nav_column_px": int(fact["nav_column_px"]),
        "nav_stack_bottom_px": 0 if form == "bottom_nav" else nav_stack_bottom,
        "nav_content_offset_px": 12 if labelled else 0,
        "page_margin_px": 16 if gutter is None else gutter,
        "shell_top_air_px": shell_top_air,
        "shell_bottom_air_px": (air if labelled else 0) if air is not None else 0,
        "dock_band_px": 72 if form == "bottom_nav" else 0,
        "scale_percent": 100,
        "sidebar_expansion": "expanded",
        "touch_surface": 0,
        "sidebar_toggle_px": sidebar_toggle,
    }
    chrome.update(override)
    return chrome


def _chrome_line(chrome: dict) -> str:
    return (CHROME_PREFIX + " "
            + " ".join(f"{key}={chrome[key]}" for key in chrome_keys()) + "\n")


def _write_run(root: pathlib.Path, frames: dict[str, np.ndarray],
               pages: dict[str, str] | None = None,
               chrome: dict | bool | None = None,
               name: str = "batch") -> pathlib.Path:
    """One published batch: pixels, and the chrome line the shell wrote beside them.

    `name` keeps the fixed `batch` directory the single-run tests already read.
    A test that stages several runs side by side names them, the way a real
    capture run is named after the batch that produced it.
    """
    run = root / name
    run.mkdir(parents=True, exist_ok=True)
    (run / METADATA).write_text(f"scenario_count={len(frames)}\n", encoding="utf-8")
    for name, image in frames.items():
        directory = run / name
        directory.mkdir(parents=True, exist_ok=True)
        Image.fromarray(image).save(directory / "image.png")
        # A dict that carries `nav_form` is the frame's chrome; any other dict
        # maps scenario names to their own chrome (or False to withhold it).
        facts = (chrome if isinstance(chrome, dict) and "nav_form" in chrome
                 else chrome.get(name) if isinstance(chrome, dict) else chrome)
        if facts is False:
            continue
        if facts is None:
            facts = _chrome(image.shape[1], image.shape[0])
        facts = dict(facts)
        facts.setdefault("sidebar_expansion", "expanded")
        facts.setdefault("touch_surface", 0)
        facts.setdefault("sidebar_toggle_px", 0)
        (directory / CHROME_FILE).write_text(
            f"CAPTURE_READY page=overview skin=dark\n{_chrome_line(facts)}",
            encoding="utf-8")
    if pages:
        rows = ["scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth"
                "\theight\tbytes\tsha256\tstatus"]
        for name, slug in pages.items():
            rows.append(f"{name}\t{slug}\tdark\t1180x780\t0\t0\t1180\t780\t0\t0\tok")
        (run / "capture-manifest.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
    return run


def _published_rows(names: dict[str, str]) -> str:
    """A run manifest in the shape a capture batch publishes."""
    rows = ["scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth"
            "\theight\tbytes\tsha256\tstatus"]
    for name, slug in names.items():
        rows.append(f"{name}\t{slug}\tdark\t1180x780\t0\t0\t1180\t780\t0\t0\tok")
    return "\n".join(rows) + "\n"


class SelfTest(unittest.TestCase):
    """Planted frames, so the thresholds are known to bite."""

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.temporary.name)
        self.addCleanup(self.temporary.cleanup)

    def measure_one(self, image: np.ndarray, page: str = "",
                    chrome: dict | bool | None = None) -> dict:
        pages = {"planted": page} if page else None
        planted_chrome = chrome
        if isinstance(planted_chrome, dict) and "nav_form" in planted_chrome:
            planted_chrome = dict(planted_chrome)
            planted_chrome.setdefault("sidebar_expansion", "expanded")
            planted_chrome.setdefault("touch_surface", 0)
            planted_chrome.setdefault("sidebar_toggle_px", 0)
        run = _write_run(self.root, {"planted": image}, pages, planted_chrome)
        return measure(run)[0]

    def test_a_frame_filling_card_is_not_waste(self) -> None:
        image = _desktop_body()
        _fill(image, 96, 708, 258, 1150, CARD)
        for row in range(110, 700, 44):
            _fill(image, row, row + 18, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertLessEqual(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_a_short_card_over_empty_ground_is_waste(self) -> None:
        image = _desktop_body()
        _fill(image, 96, 300, 258, 1150, CARD)
        for row in range(110, 290, 44):
            _fill(image, row, row + 18, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertGreater(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)
        self.assertNotEqual(frame_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_a_framed_page_may_not_leave_ground_below_its_frame(self) -> None:
        # A framed list page fills the page body; ground below the frame is
        # waste, and the limit for this shape is the strict one.
        image = _desktop_body()
        _fill(image, 96, 300, 258, 1150, CARD)
        for row in range(110, 290, 44):
            _fill(image, row, row + 18, 270, 1140, INK)
        entry = self.measure_one(image, page="logs")
        limit = limit_for(entry["scenario"], entry["tier"], page_structures(), "logs")
        self.assertEqual(limit, FRAMED_LIMIT, limit)
        self.assertGreater(entry["unused_pct"], limit, entry)
        self.assertNotEqual(frame_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_a_content_page_may_end_where_its_last_block_ends(self) -> None:
        # The peer product leaves more ground than this on the same shape, so
        # judging it by the framed rule would fail the reference itself.
        image = _desktop_body()
        _fill(image, 96, 300, 258, 1150, CARD)
        for row in range(110, 290, 44):
            _fill(image, row, row + 18, 270, 1140, INK)
        entry = self.measure_one(image, page="about")
        limit = limit_for(entry["scenario"], entry["tier"], page_structures(), "about")
        self.assertEqual(limit, CONTENT_LIMIT, limit)
        self.assertLessEqual(entry["unused_pct"], limit, entry)
        self.assertEqual(frame_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_a_frame_with_no_declared_shape_falls_back_to_the_tier_limit(self) -> None:
        # An empty `page` means the manifest declared no shape, which is the
        # one case the tier fallback exists for; an undeclared *slug* is a
        # different fact and is reported by `page_shape_findings`.
        image = _desktop_body()
        _fill(image, 96, 300, 258, 1150, CARD)
        entry = self.measure_one(image)
        limit = limit_for(entry["scenario"], entry["tier"], page_structures(), "")
        self.assertEqual(limit, fallback_limit_pct(tier(1180)), limit)

    def test_the_shell_air_is_never_waste(self) -> None:
        # A card that fills the page body exactly, leaving only the shell's
        # reserved 8u/72u air, must read as full.
        image = _desktop_body()
        _fill(image, 8 + 1, 780 - 72, 258, 1150, CARD)
        _fill(image, 40, 58, 270, 1140, INK)
        _fill(image, 600, 618, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertLessEqual(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_edge_noise_cannot_disguise_a_dead_page(self) -> None:
        image = _desktop_body()
        _fill(image, 96, 200, 258, 1150, CARD)
        _fill(image, 110, 128, 270, 1140, INK)
        # one stray row of ink at the very bottom of the box
        _fill(image, 706, 707, 258, 1150, INK)
        entry = self.measure_one(image)
        self.assertGreater(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_an_interior_ground_band_between_two_cards_is_waste(self) -> None:
        # The doctor shape: a card, a band of page ground, another card. The
        # tail is zero because the last card reaches the bottom, so only the
        # interior-band half of the metric can see this defect.
        image = _desktop_body()
        _fill(image, 96, 200, 258, 1150, CARD)
        _fill(image, 110, 128, 270, 1140, INK)
        _fill(image, 600, 700, 258, 1150, CARD)
        _fill(image, 610, 628, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertLess(entry["tail_pct"], fallback_limit_pct(tier(1180)), entry)
        self.assertGreater(entry["band_pct"], 30.0, entry)
        self.assertGreater(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_the_card_is_never_its_own_ground_reference(self) -> None:
        # A card that is the MAJORITY colour of the frame, with ground below
        # it. Sampling the ground from inside the box would read the card as
        # ground and the ground as content, and hide the whole dead tail.
        image = _desktop_body()
        _fill(image, 96, 520, 258, 1150, CARD)
        _fill(image, 110, 128, 270, 1140, INK)
        _fill(image, 500, 512, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertGreater(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_an_empty_interior_inside_a_frame_card_is_not_page_waste(self) -> None:
        # The b134 frame contract: a list card fills the page body and its
        # rows scroll inside it. Sparse rows inside that frame are the
        # frame's own viewport, not ground, and must not be reported as waste.
        image = _desktop_body()
        _fill(image, 96, 708, 258, 1150, CARD)
        for row in (140, 190, 240):
            _fill(image, row, row + 18, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertLessEqual(entry["unused_pct"], fallback_limit_pct(tier(1180)), entry)

    def test_unregistered_debt_fails_and_registered_debt_passes(self) -> None:
        image = _desktop_body()
        _fill(image, 96, 300, 258, 1150, CARD)
        _fill(image, 110, 128, 270, 1140, INK)
        entry = self.measure_one(image)
        self.assertNotEqual(frame_findings([entry], {"frames": {}, "rail": {}}), [])
        debt = {"frames": {"planted": entry["unused_pct"]}, "rail": {}}
        self.assertEqual(frame_findings([entry], debt), [])

    def test_debt_may_only_shrink(self) -> None:
        entry = dict(scenario="planted", tier="expanded", unused_pct=30.0,
                     tail_pct=30.0, band_pct=1.0)
        debt = {"frames": {"planted": 20.0}, "rail": {}}
        found = frame_findings([entry], debt)
        self.assertTrue(any("grew past its registered debt" in item for item in found), found)

    def test_a_rail_debt_cannot_grow_when_a_cap_is_tightened(self) -> None:
        results = [
            dict(chrome_band_pct=0.0, void_pct=6.2),
            dict(chrome_band_pct=0.0, void_pct=4.0),
        ]
        limits = {"chrome_band_limit_pct": 0.0, "void_limit_pct": 8.0,
                  "nav_tail_ground_limit_pct": 73.0}
        self.assertEqual(rail_debt_from_results(results, limits), {})
        previous = {"frames": {}, "rail": {"chrome_band_pct": 0.0, "void_pct": 4.4}}
        self.assertEqual(debt_growth_findings({}, {}, previous), [])
        grown = {"void_pct": 6.2}
        self.assertTrue(
            any("rail void_pct debt grew" in item
                for item in debt_growth_findings({}, grown, previous)),
            "a measured value below its cap must not become new debt")
        over_tail = [dict(chrome_band_pct=0.0, void_pct=4.0,
                          nav_tail_pct=limits["nav_tail_ground_limit_pct"] + 1.0)]
        self.assertEqual(
            rail_debt_from_results(over_tail, limits),
            {"nav_tail_pct": limits["nav_tail_ground_limit_pct"] + 1.0})

    def test_the_nav_tail_cap_follows_the_frame_height(self) -> None:
        short = dict(scenario="short", height_px=480, chrome_band_pct=0.0,
                     void_pct=0.0, nav_tail_pct=20.0)
        tall = dict(scenario="tall", height_px=1949, chrome_band_pct=0.0,
                    void_pct=0.0, nav_tail_pct=70.24)
        debt = {"frames": {}, "rail": {}}
        found = rail_findings([short, tall], debt)
        self.assertTrue(any("short" in item and "18.0% limit" in item
                            for item in found), found)
        self.assertFalse(any("tall" in item for item in found), found)
        self.assertIn("nav_tail_pct", rail_debt_from_results(
            [short, tall], navigation_limits()))

    def test_an_export_without_height_bands_is_refused(self) -> None:
        global PAGE_STRUCTURE_FILE
        original = PAGE_STRUCTURE_FILE
        document = json.loads(original.read_text(encoding="utf-8"))
        document["navigation_limits"].pop("nav_tail_limits")
        planted = self._with_export(document)
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertTrue(any("nav_tail_limits height bands" in item
                                for item in ladder_problems()))
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_a_malformed_height_band_is_refused_before_judging(self) -> None:
        global PAGE_STRUCTURE_FILE
        original = PAGE_STRUCTURE_FILE
        document = json.loads(original.read_text(encoding="utf-8"))
        document["navigation_limits"]["nav_tail_limits"]["bands"][1][
            "max_height_px"] = 700
        planted = self._with_export(document)
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertTrue(any("in no band" in item
                                for item in ladder_problems()))
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_debt_for_a_missing_scenario_is_a_violation(self) -> None:
        debt = {"frames": {"gone": 40.0}, "rail": {}}
        found = frame_findings([], debt)
        self.assertTrue(any("not in the batch" in item for item in found), found)

    def _nav_only_rail(self, image: np.ndarray) -> None:
        """Five selected/nav rows in the upper rail, no bottom chrome."""
        # The rows end above the receipt's measured stack bottom, which moves
        # with the contract band; every band is navigation by definition.
        band = window_header_band_px()
        for y in (band + 62, band + 142, band + 222, band + 302, band + 382):
            _fill(image, y, y + 40, 0, 200, (220, 238, 226))
            _fill(image, y + 12, y + 28, 34, 140, INK)

    def test_a_status_card_below_the_nav_stack_is_caught(self) -> None:
        image = _desktop_body()
        self._nav_only_rail(image)
        _fill(image, 617, 712, 18, 210, CARD)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertGreater(
            entry["chrome_band_pct"],
            navigation_limits()["chrome_band_limit_pct"], entry)
        self.assertNotEqual(rail_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_a_navigation_only_rail_passes(self) -> None:
        image = _desktop_body()
        self._nav_only_rail(image)
        entry = self.measure_one(image)
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)
        self.assertEqual(rail_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_the_navigation_column_may_not_abandon_its_lower_two_thirds(self) -> None:
        image = _desktop_body()
        self._nav_only_rail(image)
        honest = self.measure_one(image)
        self.assertLessEqual(
            honest["nav_tail_pct"],
            navigation_limits()["nav_tail_ground_limit_pct"], honest)
        sparse = _desktop_body()
        _fill(sparse, 100, 140, 0, 200, (220, 238, 226))
        _fill(sparse, 112, 128, 34, 140, INK)
        sparse_entry = self.measure_one(sparse)
        self.assertLess(honest["nav_tail_pct"], sparse_entry["nav_tail_pct"])
        self.assertGreater(
            sparse_entry["nav_tail_pct"],
            navigation_limits()["nav_tail_ground_limit_pct"], sparse_entry)
        self.assertNotEqual(
            rail_findings([sparse_entry], {"frames": {}, "rail": {}}), [])

    def test_a_dark_status_card_is_caught_too(self) -> None:
        image = _desktop_body_dark()
        for y in (100, 180, 260, 340, 420):
            _fill(image, y, y + 40, 0, 200, (6, 73, 91))
            _fill(image, y + 12, y + 28, 34, 140, (213, 241, 248))
        _fill(image, 617, 712, 18, 210, (29, 33, 38))
        entry = self.measure_one(image)
        self.assertGreater(
            entry["chrome_band_pct"],
            navigation_limits()["chrome_band_limit_pct"], entry)

    def test_a_full_width_selected_row_is_not_dead_width(self) -> None:
        # Regression for the retired `pill_tail` metric: a full-width
        # selected band is the reference's navigation geometry. Only the
        # presence of a non-navigation block below the nav stack is waste.
        image = _desktop_body()
        self._nav_only_rail(image)
        _fill(image, 140, 180, 0, 240, (220, 238, 226))
        _fill(image, 152, 168, 34, 140, INK)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)
        self.assertEqual(rail_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_the_rail_verdict_does_not_depend_on_the_skin(self) -> None:
        light = _desktop_body()
        self._nav_only_rail(light)
        _fill(light, 617, 712, 18, 210, CARD)
        dark = _desktop_body_dark()
        for y in (100, 180, 260, 340, 420):
            _fill(dark, y, y + 40, 0, 200, (6, 73, 91))
            _fill(dark, y + 12, y + 28, 34, 140, (213, 241, 248))
        _fill(dark, 617, 712, 18, 210, (29, 33, 38))
        light_entry = self.measure_one(light, chrome=_chrome(1180, 780))
        dark_entry = self.measure_one(dark, chrome=_chrome(1180, 780))
        self.assertEqual(light_entry["chrome_band_pct"], dark_entry["chrome_band_pct"],
                         (light_entry, dark_entry))

    def test_a_window_overlay_across_the_column_edge_is_not_rail_chrome(self) -> None:
        # The notice banner is laid out by the window and overhangs the rail;
        # its colour keeps going past the column's edge, so it is not a block
        # the rail spent its height on and must not be charged to it.
        image = _desktop_body()
        self._nav_only_rail(image)
        _fill(image, 617, 712, 0, 1180, CARD)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)

    def test_a_window_header_does_not_create_an_inter_navigation_void(self) -> None:
        # The title bar crosses the rail before the first destination. Its ink
        # is window chrome, so the ground below it is not a dead band owned by
        # the navigation stack.
        image = _desktop_body()
        self._nav_only_rail(image)
        without_header = self.measure_one(
            image, chrome=_chrome(1180, 780))["void_pct"]
        _fill(image, 0, window_header_band_px(), 0, 1180, CARD)
        with_header = self.measure_one(
            image, chrome=_chrome(1180, 780))["void_pct"]
        self.assertEqual(with_header, without_header, with_header)

    def test_an_overlay_inside_the_stack_is_not_a_navigation_void(self) -> None:
        # A drawer or toast may cross the rail and split a destination band.
        # Its ink is not ground, so it cannot become a 16% phantom void; the
        # same frame's status card below the stack must still be judged.
        image = _canvas(720, 480)
        self._icon_rail(image)
        bottom = int(_chrome(720, 480)["nav_stack_bottom_px"])
        baseline = self.measure_one(image)["void_pct"]
        _fill(image, 296, 339, 0, 720, CARD)
        overlaid = self.measure_one(image)
        self.assertLessEqual(overlaid["void_pct"], baseline, overlaid)
        _fill(image, bottom + 4, 463, 12, 52, CARD)
        with_card = self.measure_one(image)
        self.assertGreater(
            with_card["chrome_band_pct"],
            navigation_limits()["chrome_band_limit_pct"], with_card)

    def test_a_sparse_stack_cannot_hide_its_first_ground_band(self) -> None:
        image = _desktop_body()
        _fill(image, window_header_band_px() + 398, window_header_band_px() + 418, 8, 28, INK)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertGreater(entry["void_pct"], navigation_limits()["void_limit_pct"], entry)
        self.assertTrue(any("nav stack keeps a" in item for item in
                            rail_findings([entry], {"frames": {}, "rail": {}})), entry)

    def test_a_ground_run_ending_at_the_stack_bottom_is_a_void(self) -> None:
        image = _desktop_body()
        self._nav_only_rail(image)
        _fill(image, window_header_band_px() + 428, window_header_band_px() + 448, 8, 28, INK)
        chrome = _chrome(1180, 780, nav_stack_bottom_px=610)
        entry = self.measure_one(image, chrome=chrome)
        self.assertGreater(entry["void_pct"], navigation_limits()["void_limit_pct"], entry)

    def test_the_honest_destination_interval_still_passes_after_edge_audit(self) -> None:
        image = _desktop_body()
        self._nav_only_rail(image)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertLessEqual(entry["void_pct"], navigation_limits()["void_limit_pct"], entry)
        self.assertEqual(rail_findings([entry], {"frames": {}, "rail": {}}), [], entry)

    def test_nav_rows_below_the_old_70pct_line_are_not_accused(self) -> None:
        # The shape-blind line this judge used to guess (70% of the height)
        # accused real nav rows in short windows. The receipt's measured bottom
        # is the only line now: rows end above it, so nothing is accused.
        image = _desktop_body()
        band = window_header_band_px()
        for y in (band + 62, band + 142, band + 222, band + 302, band + 382):
            _fill(image, y, y + 44, 0, 200, (220, 238, 226))
            _fill(image, y + 14, y + 30, 34, 140, INK)
        entry = self.measure_one(image, chrome=_chrome(1180, 780))
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)

    def test_rail_rows_below_the_old_70pct_line_are_not_accused(self) -> None:
        # The exact frame shape that broke the fraction: on the 720x480 rail
        # frame the 70% line is 336 while the measured stack bottom is 398, so
        # an extra destination row landing in between is navigation, not the
        # bottom chrome card the old judge read it as.
        image = _canvas(720, 480)
        self._icon_rail(image)
        _fill(image, window_header_band_px() + 318,
              window_header_band_px() + 354, 24, 40, INK)
        entry = self.measure_one(image)
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)

    def test_a_stack_end_without_a_column_is_reported(self) -> None:
        # The column and the stack end are one fact seen from two edges; a
        # receipt that states one without the other is a shell describing
        # geometry it cannot account for, reported rather than judged.
        entry = self.measure_one(_canvas(400, 800),
                                 chrome=_chrome(400, 800, nav_stack_bottom_px=398))
        found = chrome_findings([entry])
        self.assertTrue(any("one fact seen from two edges" in item for item in found),
                        found)

    def test_a_column_without_a_stack_end_is_reported(self) -> None:
        # The other half of the pair: a columned frame that states no bottom
        # would leave the rail axis blind again, so the receipt is refused.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_stack_bottom_px=0))
        found = chrome_findings([entry])
        self.assertTrue(any("one fact seen from two edges" in item for item in found),
                        found)

    def test_a_leading_over_the_exported_budget_is_reported(self) -> None:
        # SPACEUTIL-010: a labelled column may not give away more of its own
        # width than the tier budgets. 32px was the value b158 measured by hand
        # (13.3% of 240 against a 8% budget), so it must fail here.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_content_offset_px=32))
        found = chrome_findings([entry])
        self.assertTrue(any("already paid for twice" in item for item in found), found)
        budget = int(tier_fact("expanded")["nav_leading_limit_px"])
        keeps = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_content_offset_px=budget))
        self.assertEqual(chrome_findings([keeps]), [])

    def test_a_frame_that_keeps_more_air_than_the_ceiling_is_refused(self) -> None:
        # SPACEUTIL-020: the band below the page body sits OUTSIDE the
        # measured box, so a shell that keeps more of it than the contract
        # allows spends ground that no frame can ever be charged for. The
        # reference keeps 20dp on the tracked desktop scene; the exported
        # ceiling is that plus its bounded headroom. 72px - what the surface
        # used to keep - is three and a half times the reference and must be
        # refused.
        ceiling = shell_bottom_air_limit_px()
        self.assertIsNotNone(ceiling)
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, shell_bottom_air_px=72))
        found = chrome_findings([entry])
        self.assertTrue(any("bottom air" in item for item in found), found)
        keeps = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, shell_bottom_air_px=ceiling))
        self.assertEqual(chrome_findings([keeps]), [])

    def test_a_labelled_column_without_a_leading_is_reported(self) -> None:
        # Half of the pair: a pane that labels its rows states the leading it
        # gives away, so stating none leaves that axis unmeasured.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_content_offset_px=0))
        found = chrome_findings([entry])
        self.assertTrue(any("states no leading" in item for item in found), found)

    def test_a_rail_may_not_claim_a_leading(self) -> None:
        # The other half: an icon rail centres its glyphs in the column, so a
        # nonzero leading describes geometry the form does not own.
        entry = self.measure_one(_canvas(720, 480), chrome=_chrome(720, 480,
                                                                  nav_content_offset_px=12))
        found = chrome_findings([entry])
        self.assertTrue(any("centres its glyphs" in item for item in found), found)

    def test_the_painted_leading_must_match_the_declared_leading(self) -> None:
        # A labelled column whose rail ground IS the page ground (the dark and
        # amoled skins paint both `#0F1114`) still has navigation in it. The
        # geometric overlay test cannot see that - every row crosses the column
        # edge in the same colour - so the declared toggle band, a typed shell
        # fact, is what makes the rows judgeable.
        image = _canvas(1180, 780)
        column = painted_nav_column(1180)
        _fill(image, 0, 780, 0, 1180, (15, 17, 20))
        for y in (110, 158, 206, 254, 302, 350, 398, 446):
            _fill(image, y, y + 20, 8, 34, (233, 233, 233))
        honest = self.measure_one(image, chrome=_chrome(1180, 780, nav_content_offset_px=8))
        self.assertEqual(honest.get("painted_nav_leading_px"), 8, honest)
        self.assertEqual(leading_findings([honest]), [], honest)

    def test_a_column_without_a_declared_band_still_excludes_the_title_bar(self) -> None:
        # The other half: with no typed band the geometric test is all there is,
        # so a window overlay that carries its own label inside the column is
        # not read as the pane's first navigation glyph.
        band = window_header_band_px()
        image = _canvas(1180, 780)
        _fill(image, 0, 780, 0, 1180, (15, 17, 20))
        _fill(image, band + 58, band + 92, 0, 1180, (32, 36, 42))
        _fill(image, band + 66, band + 84, 10, 30, INK)
        entry = self.measure_one(
            image,
            chrome=_chrome(1180, 780, nav_content_offset_px=8, sidebar_toggle_px=0),
        )
        self.assertIsNone(entry.get("painted_nav_leading_px"), entry)

        # SPACEUTIL-010's second half: the budget accepts 8px, but a frame
        # that states 8px and paints at 32px is still wasting the column's
        # left edge. chrome_findings alone cannot see this; the pixel leg can.
        image = _desktop_body()
        _labelled_nav(image, first_x=8)
        honest = self.measure_one(image, chrome=_chrome(1180, 780, nav_content_offset_px=8))
        self.assertEqual(leading_findings([honest]), [], honest)
        lying = _desktop_body()
        _labelled_nav(lying, first_x=32)
        entry = self.measure_one(lying, chrome=_chrome(1180, 780, nav_content_offset_px=8))
        self.assertEqual(chrome_findings([entry]), [], entry)
        found = leading_findings([entry])
        self.assertTrue(any("one fact, not two" in item for item in found), found)

    def test_a_labelled_column_with_no_glyphs_is_reported(self) -> None:
        # A receipt that states a leading in a column with no navigation ink
        # describes pixels that were never painted; refuse instead of trusting
        # the declaration.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_content_offset_px=8))
        found = leading_findings([entry])
        self.assertTrue(any("paints no navigation glyph" in item for item in found), found)

    def test_a_shell_toggle_band_is_not_the_navigation_leading(self) -> None:
        image = _desktop_body()
        _fill(image, 80, 96, 38, 42, INK)
        _labelled_nav(image, first_x=8)
        chrome = _chrome(
            1180, 780,
            nav_content_offset_px=8,
            sidebar_toggle_px=window_header_band_px() + 66,
        )
        entry = self.measure_one(image, chrome=chrome)
        self.assertEqual(entry.get("painted_nav_leading_px"), 8, entry)
        self.assertEqual(leading_findings([entry]), [], entry)
        self.assertEqual(chrome_findings([entry]), [], entry)

    def test_a_toggle_band_contradicting_the_exported_variant_is_reported(self) -> None:
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, sidebar_toggle_px=0))
        found = chrome_findings([entry])
        self.assertTrue(any("toggle band" in item for item in found), found)

    def test_the_painted_leading_leg_is_part_of_enforcement(self) -> None:
        # The leg must not be a test-only ornament: the real enforcement chain
        # has to include it. Pin the composition so removing it breaks here.
        import inspect
        source = inspect.getsource(main)
        self.assertIn("leading_findings(results)", source)

    def test_a_title_bar_crossing_the_column_is_not_a_nav_glyph(self) -> None:
        # The title bar spans the whole window with the same ground on both
        # sides of the column edge, so its product label must not be measured
        # as the sidebar's leading. The judge uses that geometry, not a
        # remembered title-bar height.
        image = _desktop_body()
        _fill(image, 0, 40, 0, 1180, (15, 17, 20))
        _fill(image, 14, 26, 19, 60, INK)
        _labelled_nav(image, first_x=8)
        entry = self.measure_one(image, chrome=_chrome(1180, 780, nav_content_offset_px=8))
        self.assertEqual(entry.get("painted_nav_leading_px"), 8, entry)
        self.assertEqual(leading_findings([entry]), [], entry)

    def test_a_published_batch_is_required_to_judge(self) -> None:
        empty = self.root / "nothing"
        empty.mkdir()
        self.assertIsNone(published_run(empty, required=1))

    def test_diagnostic_runs_never_judge(self) -> None:
        captures = self.root / "captures"
        full = _write_run(captures, {"a": _desktop_body()}, pages={"a": "overview"},
                          name="a-full")
        (full / METADATA).write_text("scenario_count=199\n", encoding="utf-8")
        partial = _write_run(captures, {"a": _desktop_body()}, name="b-partial")
        (partial / "capture-manifest.tsv").write_text(_published_rows({}), encoding="utf-8")
        (partial / METADATA).write_text("scenario_count=6\n", encoding="utf-8")
        self.assertEqual(published_run(captures, required=1), full)
        # What a full batch owes comes from the matrix, not from the largest
        # number any run has ever claimed to publish.
        self.assertIsNone(published_run(captures, required=2))

    def test_a_declared_count_does_not_make_a_run_a_publication(self) -> None:
        """The bug this rule used to have, kept as a regression.

        `scenario_count` is written before the first frame, so an interrupted
        batch declares the whole matrix while its manifest holds a row or two.
        Choosing it would judge one frame and call it the corpus.
        """
        captures = self.root / "interrupted"
        frames = {"a": _desktop_body(), "b": _desktop_body()}
        intact = _write_run(captures, frames, pages={"a": "overview", "b": "logs"},
                            name="a-intact")
        dead = _write_run(captures, frames, name="z-dead")
        # Both declared the same full matrix at start-up and the dead one sorts
        # last, so a rule that trusted the declaration would judge it.
        (intact / METADATA).write_text("scenario_count=2\n", encoding="utf-8")
        (dead / METADATA).write_text("scenario_count=2\n", encoding="utf-8")
        (dead / "capture-manifest.tsv").write_text(
            _published_rows({"a": "overview"}), encoding="utf-8")
        self.assertEqual(published_run(captures, required=2), intact)

    def test_the_matrix_defines_what_a_full_batch_owes(self) -> None:
        """Growing the matrix moves the bar; it does not disqualify the corpus.

        Measured against a synthetic matrix rather than the repository's own
        capture evidence: `.evidence/` is git-ignored, so a test that needed a
        published run passes on an operator's machine and fails in CI - the
        reachability trap `GATERUN-003` is about, reproduced in my own change.
        """
        matrix = self.root / "scripts" / "capture_slint_scenarios.tsv"
        matrix.parent.mkdir(parents=True, exist_ok=True)
        captures = self.root / "captures"
        for size in (3, 5):
            matrix.write_text("name\tpage\n"
                              + "".join(f"s{i}\tpage\n" for i in range(size)),
                              encoding="utf-8")
            self.assertEqual(matrix_scenario_count(SURFACE_SLINT, self.root), size,
                             "the bar must track the matrix")
            full = _write_run(captures, {f"s{i}": _desktop_body() for i in range(size)},
                              pages={f"s{i}": "overview" for i in range(size)},
                              name=f"full-{size}")
            self.assertEqual(published_scenario_count(full), size)
            # One row short of the same matrix must never outrank the full run.
            short = _write_run(captures, {f"s{i}": _desktop_body() for i in range(size - 1)},
                               pages={f"s{i}": "overview" for i in range(size - 1)},
                               name=f"zshort-{size}")
            self.assertEqual(published_scenario_count(short), size - 1)
            chosen = published_run(captures, root=self.root, surface=SURFACE_SLINT)
            self.assertEqual(chosen, full,
                             f"a {size}-row matrix must accept the {size}-row run only")

    # --- the surface selector -------------------------------------------
    #
    # The Iced and Slint matrices reuse scenario names, so the selector must
    # route the captures root AND the debt inventory together. Judging one
    # surface against the other's frames, or against the other's inventory,
    # is the fork this selector retires.

    def test_surface_standard_matches_cli_and_structure_gate(self) -> None:
        standard = (ROOT / "docs/SPACE_UTILIZATION_STANDARD.md").read_text(encoding="utf-8")
        gate = (ROOT / "scripts/quality/check-structure.sh").read_text(encoding="utf-8")
        self.assertEqual(surface_standard_findings(standard, gate), [])

    def test_surface_standard_rejects_drift_without_capture_data(self) -> None:
        standard = (ROOT / "docs/SPACE_UTILIZATION_STANDARD.md").read_text(encoding="utf-8")
        gate = (ROOT / "scripts/quality/check-structure.sh").read_text(encoding="utf-8")
        row = next(line for line in standard.splitlines() if line.startswith("| Bevy |"))
        for mutation in ("", row + "\n" + row, row.replace("已接入", "未接入"),
                         row.replace("--surface bevy", "--surface other"),
                         row.replace("CAPTURE_CHROME", "pending"),
                         row.replace("_bevy.json", "_iced.json")):
            with self.subTest(row=mutation):
                self.assertTrue(surface_standard_findings(standard.replace(row, mutation), gate))
        self.assertTrue(surface_standard_findings(
            standard, gate.replace("--surface bevy --enforce", "--surface bevy --report")))

    def test_the_default_surface_is_slint(self) -> None:
        self.assertEqual(build_parser().parse_args([]).surface, SURFACE_SLINT)
        self.assertEqual(build_parser().parse_args(["--report"]).surface, SURFACE_SLINT)
        # The literal callers pass no flag against is the CLI's `slint`.
        self.assertEqual(SURFACE_SLINT, "slint")

    def test_the_surface_selector_pins_the_two_roots(self) -> None:
        self.assertEqual(surface_captures("slint"), CAPTURES)
        self.assertEqual(surface_debt("slint"), DEBT_FILE)
        self.assertEqual(surface_captures("iced"), ROOT / ".evidence/captures/iced")
        self.assertEqual(surface_debt("iced"),
                         ROOT / "scripts/quality/space_utilization_debt_iced.json")
        self.assertEqual(surface_captures("bevy"), ROOT / ".evidence/captures/bevy")
        self.assertEqual(surface_debt("bevy"),
                         ROOT / "scripts/quality/space_utilization_debt_bevy.json")
        # Not the same root and not the same inventory: a shared one would let
        # one surface's frames or debt answer for the other's.
        self.assertNotEqual(surface_captures("iced"), CAPTURES)
        self.assertNotEqual(surface_debt("iced"), DEBT_FILE)
        args = build_parser().parse_args(["--surface", "iced"])
        self.assertEqual(surface_captures(args.surface), ROOT / ".evidence/captures/iced")
        self.assertEqual(build_parser().parse_args(["--surface", "iced"]).surface, "iced")
        bevy_args = build_parser().parse_args(["--surface", "bevy"])
        self.assertEqual(surface_captures(bevy_args.surface),
                         ROOT / ".evidence/captures/bevy")

    def test_the_surface_selector_routes_the_root_and_the_debt(self) -> None:
        # End to end: the same scenario name is registered in the SLINT
        # inventory and absent from the ICED one. A selector that mixed them
        # would pass the first half; routing both is what makes it fail.
        slint_root = self.root / "slint-batch-root"
        iced_root = self.root / "iced-batch-root"
        image = _desktop_body()
        _labelled_nav(image, first_x=8)
        _fill(image, 96, 300, 258, 1150, CARD)
        _fill(image, 110, 128, 270, 1140, INK)
        chrome = _chrome(1180, 780, nav_content_offset_px=8)
        _write_run(slint_root, {"shared-name": image}, chrome=chrome)
        _write_run(iced_root, {"shared-name": image}, chrome=chrome)
        slint_debt = self.root / "slint-debt.json"
        iced_debt = self.root / "iced-debt.json"
        write_debt({"frames": {"shared-name": 100.0}, "rail": {}}, slint_debt)
        write_debt({"frames": {}, "rail": {}}, iced_debt)
        global CAPTURES_ROOT, DEBT_FILE_BY_SURFACE
        kept_root, kept_debt = CAPTURES_ROOT, DEBT_FILE_BY_SURFACE
        CAPTURES_ROOT = {"slint": slint_root, "iced": iced_root}
        DEBT_FILE_BY_SURFACE = {"slint": slint_debt, "iced": iced_debt}
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                errors = io.StringIO()
                with contextlib.redirect_stderr(errors):
                    code = main(["--surface", "iced", "--enforce",
                                 "--run", str(iced_root / "batch")])
            self.assertEqual(code, 1, errors.getvalue())
            self.assertIn("not registered debt", errors.getvalue())
            # Registered in the ICED inventory, the same frame passes.
            write_debt({"frames": {"shared-name": 100.0}, "rail": {}}, iced_debt)
            with contextlib.redirect_stdout(io.StringIO()):
                errors = io.StringIO()
                with contextlib.redirect_stderr(errors):
                    code = main(["--surface", "iced", "--enforce",
                                 "--run", str(iced_root / "batch")])
            self.assertEqual(code, 0, errors.getvalue())
        finally:
            CAPTURES_ROOT = kept_root
            DEBT_FILE_BY_SURFACE = kept_debt

    def test_an_unjudged_pixel_leg_is_skipped_not_passed(self) -> None:
        empty = self.root / "empty-captures"
        empty.mkdir()
        global CAPTURES_ROOT
        kept_root = CAPTURES_ROOT
        CAPTURES_ROOT = {SURFACE_SLINT: empty, SURFACE_ICED: empty}
        try:
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors), contextlib.redirect_stdout(io.StringIO()):
                code = main(["--surface", SURFACE_SLINT, "--enforce"])
            self.assertEqual(code, SKIP_EXIT_CODE, errors.getvalue())
            self.assertNotEqual(code, 0)
            self.assertIn("skipped", errors.getvalue())
        finally:
            CAPTURES_ROOT = kept_root

    def _batch_without_pixels(self, name: str) -> pathlib.Path:
        """A published batch whose manifest claims frames but ships no image.

        `published_run` selects a batch by its `status=ok` manifest rows, not by
        the pixels beside them, so this run is eligible while `measure()` drops
        every scenario for a missing `image.png` and returns nothing. That is
        the fake green this test pins: a batch the judge selected but could not
        measure must never be reported as `0 frames judged, violations=0`.
        """
        run = self.root / "captures" / name
        run.mkdir(parents=True)
        (run / METADATA).write_text("scenario_count=1\n", encoding="utf-8")
        (run / "capture-manifest.tsv").write_text(
            _published_rows({"planted": "overview"}), encoding="utf-8")
        return run

    def test_a_selected_batch_with_no_pixels_is_not_a_pass(self) -> None:
        run = self._batch_without_pixels("hollow")
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors), contextlib.redirect_stdout(io.StringIO()):
            code = main(["--surface", SURFACE_SLINT, "--enforce", "--run", str(run)])
        self.assertEqual(code, 1, errors.getvalue())
        self.assertIn("no measurable frame", errors.getvalue())
        self.assertNotIn("0 frames judged", errors.getvalue())

    def test_a_selected_batch_with_no_pixels_is_skipped_when_reporting(self) -> None:
        run = self._batch_without_pixels("hollow-report")
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors), contextlib.redirect_stdout(io.StringIO()):
            code = main(["--surface", SURFACE_SLINT, "--run", str(run)])
        self.assertEqual(code, SKIP_EXIT_CODE, errors.getvalue())
        self.assertIn("no measurable frame", errors.getvalue())

    # --- page-shape honesty ---------------------------------------------

    def test_a_manifest_page_the_contract_does_not_own_is_reported(self) -> None:
        # `limit_for` would fall back to the tier limit, i.e. judge the frame
        # by a number nobody declared for this shape. Reported instead.
        run = _write_run(self.root, {"planted": _desktop_body()},
                         {"planted": "not-a-shape"})
        entry = measure(run)[0]
        found = page_shape_findings([entry])
        self.assertTrue(any("does not own" in item for item in found), found)

    def test_a_declared_shape_the_contract_owns_is_not_reported(self) -> None:
        run = _write_run(self.root, {"planted": _desktop_body()}, {"planted": "logs"})
        entry = measure(run)[0]
        self.assertEqual(entry["page"], "logs")
        self.assertEqual(page_shape_findings([entry]), [], entry)

    def test_a_frame_that_declares_no_shape_keeps_the_fallback(self) -> None:
        # No manifest row at all is "no shape declared", not "a shape nobody
        # owns": the tier fallback is right there and must not be reported.
        entry = self.measure_one(_desktop_body())
        self.assertEqual(entry["page"], "")
        self.assertEqual(page_shape_findings([entry]), [], entry)

    def test_the_page_shape_leg_is_part_of_enforcement(self) -> None:
        # Not a test-only ornament: removing it from `main` breaks here.
        import inspect
        source = inspect.getsource(main)
        self.assertIn("page_shape_findings(results)", source)

    # --- one judge, two surfaces ----------------------------------------

    def test_an_iced_frame_passes_the_same_receipt_checks_as_a_slint_frame(self) -> None:
        # The judge is surface-blind: a frame whose receipt and pixels agree is
        # judged the same whichever surface painted it. The Iced matrix
        # publishes the same 1180x780 labelled pane and 720x480 icon rail, so
        # both planted Iced shapes must come back clean on the receipt axes.
        image = _desktop_body()
        _labelled_nav(image, first_x=8)
        labelled = self.measure_one(image, chrome=_chrome(1180, 780,
                                                          nav_content_offset_px=8))
        self.assertEqual(chrome_findings([labelled]), [], labelled)
        self.assertEqual(leading_findings([labelled]), [], labelled)
        self.assertEqual(labelled["painted_nav_leading_px"], 8, labelled)
        self.assertEqual(rail_findings([labelled], {"frames": {}, "rail": {}}), [], labelled)
        rail = _canvas(720, 480)
        self._icon_rail(rail)
        medium = self.measure_one(rail)
        self.assertEqual(chrome_findings([medium]), [], medium)
        self.assertEqual(rail_findings([medium], {"frames": {}, "rail": {}}), [], medium)

    def _with_export(self, document: dict):
        """Point the judge at a planted export for the body of a test."""
        path = self.root / "planted-structure.json"
        path.write_text(json.dumps(document), encoding="utf-8")
        return path

    def test_the_ladder_boundaries_come_from_the_export(self) -> None:
        # A ladder with different boundaries must move the tiers with it.
        # This is the proof that the judge reads the exported table instead
        # of the boundaries it used to remember (700 and 1000).
        planted = self._with_export({
            "version": 4, "pages": [], "slugs": [],
            "chrome_keys": CHROME_KEYS_FOR_TEST,
            "navigation_limits": {"chrome_band_limit_pct": 0.0,
                                  "void_limit_pct": 8.0,
                                  "nav_tail_ground_limit_pct": 73.0,
                                  "nav_tail_limits": NAV_TAIL_LIMITS_FOR_TEST},
            "tiers": [
                {"id": "compact", "min_width_px": 0, "max_width_px": 500,
                 "nav_form": "bottom_nav", "nav_column_px": 0,
                 "max_nav_column_px": 0, "nav_leading_limit_px": 0,
                 "labelled_sidebar": False, "proxy_node_columns": 1,
                 "overview_card_columns": 1, "fallback_ground_limit_pct": 8.0},
                {"id": "expanded", "min_width_px": 500, "max_width_px": None,
                 "nav_form": "standard", "nav_column_px": 200, "max_nav_column_px": 200,
                 "nav_leading_limit_px": 16,
                 "labelled_sidebar": True, "proxy_node_columns": 3,
                 "overview_card_columns": 2, "fallback_ground_limit_pct": 12.0},
            ],
        })
        global PAGE_STRUCTURE_FILE
        original = PAGE_STRUCTURE_FILE
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertEqual(tier(480), "compact")
            self.assertEqual(tier(520), "expanded")
            self.assertEqual(painted_nav_column(480), 0)
            self.assertEqual(painted_nav_column(520), 200)
            self.assertEqual(fallback_limit_pct("expanded"), 12.0)
            self.assertEqual(ladder_problems(), [])
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_a_ladder_without_a_tier_table_is_refused(self) -> None:
        # The judge keeps no boundaries of its own, so an export that carries
        # no ladder cannot be judged at all rather than silently judged by
        # remembered numbers.
        planted = self._with_export({"version": 1, "pages": [], "slugs": []})
        global PAGE_STRUCTURE_FILE
        original = PAGE_STRUCTURE_FILE
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertEqual(ladder_problems(),
                             ["page-structure.json carries no viewport ladder; "
                              "rerun export_page_structure"])
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_a_gapped_ladder_is_refused(self) -> None:
        # Half-open spans must tile the axis. A ladder with a gap would leave
        # a width that belongs to no tier, and the judge would pick a limit
        # for it anyway.
        planted = self._with_export({
            "version": 4, "pages": [], "slugs": [],
            "chrome_keys": CHROME_KEYS_FOR_TEST,
            "navigation_limits": {"chrome_band_limit_pct": 0.0,
                                  "void_limit_pct": 8.0,
                                  "nav_tail_ground_limit_pct": 73.0,
                                  "nav_tail_limits": NAV_TAIL_LIMITS_FOR_TEST},
            "tiers": [
                {"id": "compact", "min_width_px": 0, "max_width_px": 500,
                 "nav_form": "bottom_nav", "nav_column_px": 0,
                 "labelled_sidebar": False, "proxy_node_columns": 1,
                 "overview_card_columns": 1, "fallback_ground_limit_pct": 8.0},
                {"id": "expanded", "min_width_px": 600, "max_width_px": None,
                 "nav_form": "standard", "nav_column_px": 200, "max_nav_column_px": 200,
                 "labelled_sidebar": True, "proxy_node_columns": 3,
                 "overview_card_columns": 2, "fallback_ground_limit_pct": 12.0},
            ],
        })
        global PAGE_STRUCTURE_FILE
        original = PAGE_STRUCTURE_FILE
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertTrue(any("in no tier" in item for item in ladder_problems()),
                            ladder_problems())
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_a_narrow_tier_frame_is_never_measured_as_a_sidebar_frame(self) -> None:
        # The defect this retires: 800..999 was judged as if it had no
        # sidebar while the surface drew a 240px column, and 1000+ was
        # measured as a sidebar frame even in a tier that draws none. The
        # answer now comes from one exported fact per tier.
        self.assertEqual(tier(820), "medium")
        self.assertEqual(tier(1180), "expanded")
        self.assertEqual(shell_bottom_air_px(_chrome(1180, 780)),
                         shell_bottom_air_reference_px())
        self.assertEqual(shell_bottom_air_px(_chrome(820, 480)), 0)
        entry = self.measure_one(_canvas(820, 480))
        self.assertNotIn("chrome_band_pct", entry, entry)

    def test_the_medium_tier_pays_its_rail_and_keeps_its_bottom(self) -> None:
        # SPACEUTIL-006, measured rather than asserted: a 720x480 desktop frame
        # reserves the exported 64px icon rail, so its page body starts at the
        # rail's edge, and because that form owns no bar the shell reserves no
        # dock band - the 72 rows this window used to spend on a phone's bottom
        # bar belong to the page now. The labelled column keeps its own numbers.
        medium = _chrome(820, 480)
        self.assertEqual(painted_nav_column(820), 64)
        self.assertTrue(owns_nav_column(medium))
        self.assertEqual(content_box(820, 480, medium)[0], 66)
        self.assertEqual(content_box(820, 480, medium)[2], 64 + page_margin_px(medium))
        self.assertEqual(content_box(820, 480, medium)[5], 479)
        desktop = _chrome(1180, 780)
        self.assertEqual(painted_nav_column(1180), 240)
        self.assertEqual(content_box(1180, 780, desktop)[0], 242)
        self.assertTrue(owns_nav_column(desktop))
        # And no column at all where the exported form is a bottom bar.
        phone = _chrome(400, 800)
        self.assertEqual(painted_nav_column(400), 0)
        self.assertFalse(owns_nav_column(phone))
        self.assertEqual(content_box(400, 800, phone)[0], 2)
        self.assertTrue(phone["dock_band_px"] > 0)

    def test_the_phone_dock_band_is_shell_chrome_and_not_page_content(self) -> None:
        # The labelled column comes off the box horizontally; a phone's bar is
        # the same fact on the other axis, and the published receipts already
        # say so (`dock_band_px=84` with `shell_bottom_air_px=0` on a 400x800
        # frame). The box therefore ends above the band - otherwise the bar's
        # own glyphs are the last "content" a phone page has, every honest page
        # tail is relabelled an interior band, and the rows the bar reserved are
        # billed to the page that never used them.
        phone = _chrome(400, 800)
        band = int(phone["dock_band_px"])
        self.assertGreater(band, 0)
        self.assertEqual(content_box(400, 800, phone)[5], 800 - 1 - band)
        # A page body with nothing of its own in it reads as one empty body,
        # not as a page whose content ends at the bar.
        empty = self.measure_one(_phone_body())
        self.assertEqual(empty["tail_pct"], 100.0, empty)
        self.assertEqual(empty["band_pct"], 0.0, empty)
        # A short block at the top is the page's own content, and everything
        # under it is its tail - one band, no invented interior dead space.
        image = _phone_body()
        _fill(image, 40, 120, 20, 380, CARD)
        _fill(image, 60, 78, 40, 360, INK)
        entry = self.measure_one(image)
        self.assertGreater(entry["tail_pct"], 50.0, entry)
        self.assertEqual(entry["band_pct"], 0.0, entry)

    def test_a_frame_that_says_nothing_about_its_chrome_is_not_measured(self) -> None:
        # The whole point of the receipt: without it the judge would have to
        # remember a padding, which is the second source SPACEUTIL-007 retires.
        entry = self.measure_one(_desktop_body(), chrome=False)
        self.assertIsNone(entry["chrome"], entry)
        self.assertNotIn("unused_pct", entry, entry)
        found = chrome_findings([entry])
        self.assertTrue(any("no CAPTURE_CHROME line" in item for item in found), found)
        # And it is not silently judged against a remembered box either.
        self.assertEqual(frame_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_the_measurement_box_follows_the_receipt(self) -> None:
        # A shell that paints a deeper margin gets a deeper box, with no edit
        # to this file: the box is the frame's, not the judge's.
        gutter = page_padding_px()
        remembered = content_box(1180, 780, _chrome(1180, 780))
        deeper = content_box(1180, 780, _chrome(1180, 780, page_margin_px=64))
        self.assertEqual(remembered[2], 240 + gutter)
        self.assertEqual(deeper[2], 240 + 64)
        self.assertEqual(deeper[4], remembered[4])

    def test_a_frame_keeping_a_private_gutter_is_reported(self) -> None:
        # `SPACEUTIL-018`: three surfaces each kept their own gutter (30u, a
        # 16/24/40/48 ramp, 12px). The box follows the receipt, so a frame may
        # still be *measured* in the room it painted - but it must not be
        # allowed to call that the rule. The verdict is a refusal to let a
        # surface re-fork one exported number.
        for wrong in (30, 40, 12):
            entry = self.measure_one(
                _desktop_body(), chrome=_chrome(1180, 780, page_margin_px=wrong))
            found = chrome_findings([entry])
            self.assertTrue(
                any(f"kept {wrong}px" in item and "gutter" in item for item in found),
                (wrong, found))
        # The exported value itself passes, so this leg is not a blanket ban.
        entry = self.measure_one(_desktop_body(), chrome=_chrome(1180, 780))
        self.assertEqual(
            [item for item in chrome_findings([entry]) if "gutter" in item], [])

    def test_a_column_that_disagrees_with_the_ladder_is_reported(self) -> None:
        # The private 228 this surface used to keep is caught per frame now,
        # not by pinning two source files against each other.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, nav_column_px=228))
        found = chrome_findings([entry])
        self.assertTrue(any("reserved 228px" in item for item in found), found)

    def test_a_collapsed_desktop_preference_uses_the_exported_rail_variant(self) -> None:
        # FlClash lets a desktop user collapse the labelled pane. The frame is
        # legal only when it states that preference and paints the exported
        # 64px rail; judging it as an expanded-tier default would be a second
        # resolution of the same owner preference.
        chrome = _chrome(
            1180, 780,
            nav_form="rail",
            nav_column_px=64,
            nav_stack_bottom_px=window_header_band_px() + 360,
            nav_content_offset_px=0,
            page_margin_px=16,
            shell_top_air_px=0,
            shell_bottom_air_px=0,
            sidebar_expansion="collapsed",
        )
        self.assertEqual(chrome_findings([dict(scenario="collapsed", tier="expanded", chrome=chrome)]), [])

    def test_a_collapsed_desktop_frame_may_not_keep_the_expanded_column(self) -> None:
        chrome = _chrome(1180, 780, sidebar_expansion="collapsed")
        found = chrome_findings([
            dict(scenario="mislabelled", tier="expanded", chrome=chrome)
        ])
        self.assertTrue(any("reserved 240px" in item for item in found), found)
        self.assertTrue(any("variant says rail" in item for item in found), found)

    def test_an_unknown_preference_cannot_select_a_variant(self) -> None:
        chrome = _chrome(1180, 780, sidebar_expansion="maybe")
        found = chrome_findings([
            dict(scenario="unknown", tier="expanded", chrome=chrome)
        ])
        self.assertTrue(any("belongs to no exported expanded sidebar variant" in item
                            for item in found), found)

    def test_a_dock_band_without_a_bar_is_reported(self) -> None:
        # SPACEUTIL-006's defect, seen from the receipt side: a desktop frame
        # that pays a band while mounting a column reserves air for nothing.
        entry = self.measure_one(_desktop_body(),
                                 chrome=_chrome(1180, 780, dock_band_px=72))
        found = chrome_findings([entry])
        self.assertTrue(any("a band belongs to a bar" in item for item in found), found)

    def test_an_icon_rail_describes_itself_and_is_not_accused(self) -> None:
        # The medium frame says rail/64/no band, which is exactly what the
        # exported ladder owns for that tier, so nothing is reported - and the
        # rail axis judges it by the same receipt rule as a labelled pane: this
        # planted canvas paints no bands at all, so there is no rail verdict,
        # and the icon rail's real frames are judged below via the medium tier.
        entry = self.measure_one(_canvas(720, 480))
        self.assertEqual(nav_form(entry["chrome"]), "rail", entry)
        self.assertEqual(chrome_findings([entry]), [], entry)
        self.assertNotIn("chrome_band_pct", entry, entry)

    def _icon_rail(self, image: np.ndarray) -> None:
        """A medium frame's rail: background, one selected wash, eight glyphs.

        The stack starts below the band the same frame's receipt says it
        mounted (b207: a desktop rail keeps its window controls), so the
        planted pixels and the planted receipt describe one geometry.
        """
        top = int(_chrome(image.shape[1], image.shape[0])["shell_top_air_px"])
        _fill(image, 0, image.shape[0], 0, 64, (241, 246, 237))
        for index in range(8):
            box = top + 18 + index * 48
            _fill(image, box + 10, box + 26, 24, 40, INK)
        _fill(image, top + 18, top + 54, 0, 64, (220, 238, 226))

    def test_an_icon_rail_frame_is_judged_by_the_same_receipt_rule(self) -> None:
        # SPACEUTIL-009 opens the rail axis to the icon rail: the receipt says
        # where the stack ends, so the medium tier is judged on the same terms
        # as the labelled pane - rows above the measured bottom are navigation,
        # and a card parked below it is the rail spending itself on chrome.
        image = _canvas(720, 480)
        self._icon_rail(image)
        bottom = int(_chrome(720, 480)["nav_stack_bottom_px"])
        _fill(image, bottom + 4, 463, 12, 52, CARD)
        entry = self.measure_one(image)
        self.assertGreater(
            entry["chrome_band_pct"],
            navigation_limits()["chrome_band_limit_pct"], entry)
        self.assertNotEqual(rail_findings([entry], {"frames": {}, "rail": {}}), [])

    def test_a_toast_over_the_icon_rail_is_window_overlay(self) -> None:
        # The compact notice banner is centred by the window and overhangs the
        # 64px rail; its paint continues across the column edge, so it is not
        # charged to a rail that never painted it.
        image = _canvas(720, 480)
        self._icon_rail(image)
        bottom = int(_chrome(720, 480)["nav_stack_bottom_px"])
        _fill(image, bottom + 4, 463, 0, 720, CARD)
        entry = self.measure_one(image)
        self.assertEqual(entry["chrome_band_pct"], 0.0, entry)

    def test_the_exported_column_never_breaches_its_own_ceiling(self) -> None:
        # The ratio standard is checked against the real export, so a tier that
        # grabbed more width than the standard allows fails here rather than
        # winning an argument about how the reference product looks.
        for fact in ladder():
            self.assertLessEqual(
                fact["nav_column_px"],
                fact["max_nav_column_px"],
                f"{fact['id']} reserves {fact['nav_column_px']}px, ceiling "
                f"{fact['max_nav_column_px']}px",
            )
            self.assertEqual(
                fact["touch_nav_form"], "bottom_nav",
                "a touch surface navigates with a bar at every width")

    def test_the_rail_caps_come_from_the_export(self) -> None:
        global PAGE_STRUCTURE_FILE
        # A planted export that tightens the void cap must change enforcement;
        # otherwise the judge is still comparing against a remembered number.
        image = _canvas(720, 480)
        self._icon_rail(image)
        entry = self.measure_one(image)
        debt = {"frames": {}, "rail": {}}
        self.assertEqual(rail_findings([entry], debt), [], entry)
        original = PAGE_STRUCTURE_FILE
        document = json.loads(original.read_text(encoding="utf-8"))
        document["navigation_limits"]["void_limit_pct"] = 0.0
        planted = self._with_export(document)
        PAGE_STRUCTURE_FILE = planted
        try:
            self.assertNotEqual(rail_findings([entry], debt), [], entry)
        finally:
            PAGE_STRUCTURE_FILE = original

    def test_the_planted_origins_follow_the_contract_band(self) -> None:
        # SPACEUTIL-015's defect was a planted receipt that started the page
        # body at the window top: the fixture was self-consistent at 8/0, so
        # every planted pixel moved with it and the self-test stayed green.
        # The one truth for where a frameless desktop's page body may start is
        # the contract's own band, read out of the source that owns it - not a
        # number this file remembers.
        band = window_header_band_px()
        rail = _chrome(720, 480)
        labelled = _chrome(1180, 780)
        # A rail frame keeps no page air of its own, so its top distance IS the
        # mounted band; the labelled desktop adds its own page breath on top.
        self.assertEqual(int(rail["shell_top_air_px"]), band, rail)
        self.assertGreater(int(labelled["shell_top_air_px"]), band, labelled)
        # The planted pixels must say the same thing: navigation starts below
        # the band the receipt declares, never inside it.
        image = _canvas(720, 480)
        self._icon_rail(image)
        column = painted_nav_column(720)
        strip = image[:, 0:column].astype(int)
        ground = np.median(strip[image.shape[0] // 2, 4:10].reshape(-1, 3), axis=0)
        ink = (np.abs(strip - ground).sum(axis=2) > 14).mean(axis=1) > 0.01
        first = next(y for y, painted in enumerate(ink) if painted)
        self.assertGreaterEqual(first, band,
                                f"planted nav starts at y{first}, inside the {band}px band")

    def test_the_planted_fixture_moves_with_the_contract_band(self) -> None:
        # The fixture is not allowed to remember 38/46/104. Re-point the judge
        # at a contract copy whose Windows/Linux branch is 40: every derived
        # planted fact must move by the same 2px, so a stale hard-coded origin
        # would fail this test instead of silently agreeing with itself.
        original = globals()["WINDOW_CHROME_FILE"]
        source = original.read_text(encoding="utf-8")
        shifted = re.sub(
            r"CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX: u32 = \d+",
            "CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX: u32 = 40",
            source,
        )
        self.assertNotEqual(source, shifted)
        with tempfile.TemporaryDirectory() as directory:
            planted = pathlib.Path(directory) / "window_chrome.rs"
            planted.write_text(shifted, encoding="utf-8")
            globals()["WINDOW_CHROME_FILE"] = planted
            try:
                self.assertEqual(window_header_band_px(), 40)
                rail = _chrome(720, 480)
                labelled = _chrome(1180, 780)
                self.assertEqual(int(rail["shell_top_air_px"]), 40, rail)
                self.assertEqual(int(labelled["shell_top_air_px"]), 48, labelled)
                self.assertEqual(int(rail["nav_stack_bottom_px"]), 438, rail)
                self.assertEqual(int(labelled["nav_stack_bottom_px"]), 486, labelled)
                self.assertEqual(int(labelled["sidebar_toggle_px"]), 106, labelled)
            finally:
                globals()["WINDOW_CHROME_FILE"] = original


def surface_standard_findings(standard: str, gate: str) -> list[str]:
    """Check the L2 execution table even on CI trees without pixel batches."""
    header = "| 表面 | 回执 | 判定器 | 结构门 enforce 腿 | 独立欠账台账 |"
    if standard.count(header) != 1:
        return ["expected one surface execution table in SPACE_UTILIZATION_STANDARD.md"]
    table = standard.split(header, 1)[1].strip().split("\n\n", 1)[0]
    rows = [[cell.strip() for cell in line.strip("|").split("|")]
            for line in table.splitlines()[1:]]
    expected = [["Android Compose", "不参与", "不参与", "不参与"]]
    problems = []
    parser = build_parser()
    default = parser.get_default("surface")
    if set(CAPTURES_ROOT) != set(DEBT_FILE_BY_SURFACE):
        problems.append("capture roots and debt files must cover the same surfaces")
    for surface, debt in DEBT_FILE_BY_SURFACE.items():
        if parser.parse_args(["--surface", surface]).surface != surface:
            problems.append(f"CLI does not select {surface}")
        expected.append([surface.title(), f"`--surface {surface}`", "已接入", f"`{debt.name}`"])
        if not debt.is_file() or list(DEBT_FILE_BY_SURFACE.values()).count(debt) != 1:
            problems.append(f"{surface}: missing or shared debt file: {debt}")
        selector = "" if surface == default else f" --surface {surface}"
        command = f"gate python3 scripts/parity/space_utilization.py{selector} --enforce"
        if command not in gate.splitlines():
            problems.append(f"missing structure leg: {command}")
    for row in rows:
        if len(row) != 5 or (row[0] != "Android Compose" and row[1] != "`CAPTURE_CHROME`"):
            problems.append(f"invalid surface receipt: {row}")
    actual = [[row[0], *row[2:]] for row in rows]
    if sorted(actual) != sorted(expected):
        problems.append(f"surface execution table differs from the CLI: {actual} != {expected}")
    return problems


def self_test(argv: list[str] | None = None) -> int:
    from test_content_visibility import ContentVisibilityTests

    suite = unittest.TestLoader().loadTestsFromTestCase(SelfTest)
    suite.addTests(unittest.TestLoader().loadTestsFromTestCase(ContentVisibilityTests))
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1




def build_parser() -> argparse.ArgumentParser:
    """The judge's command line, so the default surface is testable."""
    parser = argparse.ArgumentParser()
    parser.add_argument("--run", type=pathlib.Path)
    parser.add_argument("--surface",
                        choices=tuple(dict.fromkeys((*SURFACES, *DEBT_FILE_BY_SURFACE))),
                        default=SURFACE_SLINT,
                        help="which surface's published batch to judge "
                             "(default: slint)")
    parser.add_argument("--current", action="store_true",
                        help="measure a new product capture, never inherit archived debt")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--report", action="store_true")
    parser.add_argument("--enforce", action="store_true")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--update-debt", action="store_true")
    parser.add_argument("--bootstrap", action="store_true",
                        help="allow the first debt baseline to be written")
    parser.add_argument("--check-export", action="store_true",
                        help="check that the exported page-shape table is current")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)

    if args.self_test:
        return self_test()
    if args.check_export:
        if not export_is_built():
            # Nothing to compare the committed export against. Say so instead of
            # reporting either a pass (no check ran) or a failure (a workflow
            # that is not allowed to compile cannot have built it).
            print("space-utilization: skipped; the page structure exporter is "
                  "not built, so the committed export could not be re-derived",
                  file=sys.stderr)
            return SKIP_EXIT_CODE
        problems = export_is_fresh()
        for problem in problems:
            print(f"space-utilization: {problem}", file=sys.stderr)
        if problems:
            return 1
        print("space-utilization: the exported page-shape table is current")
        return 0
    surface = args.surface
    # The unversioned invocation belongs to the archived quality audit. NSH
    # never had a historical corpus or baseline. Current diagnostics start
    # from zero exceptions and cannot append debt to any previous product.
    current = args.current or surface == "nsh"
    if current and (surface not in SURFACES or args.update_debt or args.bootstrap):
        print("current diagnostics require NSH or Slint and forbid archived debt updates", file=sys.stderr)
        return 1
    capture_root = ROOT / ".evidence/captures" / PRODUCT_LINE / surface if current else surface_captures(surface)
    run = args.run or published_run(capture_root, surface)
    if run is None or not run.is_dir():
        print("space-utilization: skipped; no published full-matrix batch; "
              "the pixel leg cannot judge until a capture batch exists",
              file=sys.stderr)
        return SKIP_EXIT_CODE
    # No ladder, no verdict: the judge keeps no boundaries of its own, so a
    # missing or gapped export must stop the pixel leg instead of silently
    # falling back to remembered numbers.
    problems = ladder_problems()
    if problems:
        for problem in problems:
            print(f"space-utilization: {problem}", file=sys.stderr)
        return 1
    results = measure(run)
    debt = {"frames": {}, "rail": {}} if current else read_debt(surface_debt(surface))

    # A batch that publishes manifest rows but yields no measurable frame is the
    # same fake green as "no batch at all": the judge looked at nothing and the
    # standard stayed satisfied. `measure()` drops a scenario whose `image.png`
    # is absent, so a run can pass the publication check and still measure zero
    # frames. That is not a pass - the pixel leg has no verdict to give - so it
    # must fail under `--enforce` and skip otherwise, never print
    # "0 frames judged, violations=0" or emit an empty report as if it were one.
    if not results:
        if args.enforce:
            print("space-utilization violation: the published batch "
                  f"`{run.name}` contains no measurable frame (every scenario "
                  "lacks a readable image.png); the pixel leg has no verdict "
                  "and must not be reported as a pass", file=sys.stderr)
            return 1
        print("space-utilization: skipped; the published batch "
              f"`{run.name}` contains no measurable frame, so the pixel leg "
              "has nothing to judge", file=sys.stderr)
        return SKIP_EXIT_CODE

    if args.json:
        print(json.dumps(dict(run=run.name, surface=surface, results=results),
                         ensure_ascii=False))
        return 0
    if args.report:
        report(results, surface)
        return 0
    if args.update_debt:
        first_baseline = not surface_debt(surface).is_file()
        if first_baseline and not args.bootstrap:
            print("space-utilization: the debt inventory does not exist; pass "
                  "--bootstrap once to write the first baseline, afterwards "
                  "--update-debt may only shrink it", file=sys.stderr)
            return 1
        structures = page_structures()
        measured = [entry for entry in results if "unused_pct" in entry]
        frames = {entry["scenario"]: entry["unused_pct"] for entry in measured
                  if entry["unused_pct"] > limit_for(entry["scenario"], entry["tier"],
                                                    structures, entry.get("page", ""))}
        rail = rail_debt_from_results(results, navigation_limits())
        grew = debt_growth_findings(frames, rail, debt, first_baseline)
        if grew:
            print(f"space-utilization: refusing to register new debt: {grew}",
                  file=sys.stderr)
            return 1
        if first_baseline:
            print(f"space-utilization: writing the first debt baseline "
                  f"({len(frames)} frame(s))")
        lost = sorted(set(debt["frames"]) - set(frames))
        document = dict(version=1, frames=frames, rail=rail)
        write_debt(document, surface_debt(surface))
        print(f"space-utilization: debt inventory now {len(frames)} frame(s)"
              + (f", closed {len(lost)}: {lost}" if lost else ""))
        return 0

    policy = json.loads(PAGE_STRUCTURE_FILE.read_text(encoding="utf-8")).get("primary_content")
    # A named CI run may also be a full publication, not a diagnostic crop.
    full_batch = args.run is None or published_scenario_count(run) >= scenario_count(surface)
    # The primary-content contract names the scenes that owe a native receipt
    # per surface. A surface with no declared scenes (NSH's current diagnostics)
    # owes none; a surface whose name is absent from the contract must not be
    # measured against another surface's scenario list.
    content_findings = (
        required_content_findings(results, policy, surface, full_batch=full_batch)
        if surface in policy.get("scenarios", {})
        else []
    )
    findings = (chrome_findings(results) + leading_findings(results)
                + content_findings
                + frame_findings(results, debt) + page_shape_findings(results)
                + rail_findings(results, debt))
    if args.enforce:
        if findings:
            for finding in findings:
                print(f"space-utilization violation: {finding}", file=sys.stderr)
            return 1
        print(f"space-utilization: {len(results)} frames judged against "
              f"{run.name}, violations={len(findings)}")
        return 0
    report(results, surface)
    for finding in findings:
        print(f"  finding: {finding}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
