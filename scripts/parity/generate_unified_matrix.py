#!/usr/bin/env python3
"""Generate capture requests, never receipts, for the two product surfaces.

Each rendered feature has a standard and compact request. Theme checks use
four skins per route. NSH names the native route and the shared body shape
separately; Slint's selector already names its shape. The extra Slint fixture
columns and all surface-owned rows survive regeneration.
"""

import json
import re
import sys
from pathlib import Path

from surface_catalogue import CANONICAL_MATRIX, SURFACES

ROOT = Path(__file__).resolve().parents[2]
PARITY_RS = ROOT / "crates/infiltrator-contract/src/parity.rs"
PAGE_STRUCTURE = ROOT / "crates/infiltrator-contract/assets/page-structure.json"

NON_RENDERED_SHARED_FEATURES = frozenset({"shell-keyboard-focus"})
BUSINESS_SKIN = "forest"
THEMES = ("dark", "light", "forest", "amoled")

# Common inspection ID, NSH native route, Slint selector.
CORE_PAGES = [
    (name, name, name) for name in (
        "overview", "proxies", "rules", "settings", "profiles", "connections",
        "logs", "runtime", "dns", "doctor", "sync",
    )
] + [
    ("app-routing", "app_routing", "app_routing"),
    ("editor", "editor", "editor"),
    ("mixin", "editor", "editor"),
    ("filter", "profiles", "filters"),
    ("about", "about", "about"),
]


def parse_features():
    """Read the Rust feature declarations without requiring the build lane."""
    pattern = re.compile(
        r'=>\s*\(\s*"([^"]+)"\s*,\s*"([^"]*)"\s*,\s*"([^"]*)"\s*,\s*\['
    )
    rows = pattern.findall(PARITY_RS.read_text(encoding="utf-8"))
    if not rows or len({row[0] for row in rows}) != len(rows):
        raise ValueError("missing or duplicate parity declarations")
    return [row for row in rows if row[0] not in NON_RENDERED_SHARED_FEATURES]


def exported_shapes() -> set[str]:
    document = json.loads(PAGE_STRUCTURE.read_text(encoding="utf-8"))
    return {entry["slug"] for entry in document["slugs"]}


def shape_for_selector(surface: str, selector: str) -> str:
    if surface not in SURFACES:
        raise ValueError(f"unknown surface: {surface}")
    if selector not in exported_shapes():
        raise ValueError(f"no exported page shape for {surface} selector {selector!r}")
    return selector


def business_shape(nsh: str, slint: str) -> str:
    """The shared workbench shape, not a fallback to an unrelated page."""
    return shape_for_selector("slint", slint) if slint else shape_for_selector("nsh", nsh)


def generate_surface_tsv(surface: str, out_path: Path):
    if surface not in SURFACES:
        raise ValueError(f"unknown surface: {surface}")
    native = surface == "nsh"
    lines = ["name\tpage\tshape\tskin\twindow_size\tinteraction\tsidebar_expansion\n"
             if native else "name\tpage\tskin\twindow_size\n"]

    def row(name, page, shape, skin, size, interaction=""):
        if native:
            return f"{name}\t{page}\t{shape}\t{skin}\t{size}\t{interaction}\texpanded\n"
        return f"{name}\t{page}\t{skin}\t{size}\n"

    for fid, nsh, slint in sorted(parse_features()):
        page = nsh if native else slint
        if not page:
            continue
        shape = business_shape(nsh, slint)
        for viewport, size in (("standard", "1180x780"), ("compact", "720x480")):
            lines.append(row(f"{fid}-{viewport}", page, shape, BUSINESS_SKIN, size, fid))
    for name, nsh, slint in CORE_PAGES:
        page = nsh if native else slint
        shape = shape_for_selector(surface, page)
        for theme in THEMES:
            lines.append(row(f"{name}-{theme}", page, shape, theme, "1180x780"))
    out_path.write_text("".join(lines), encoding="utf-8")


def generated_rows(surface: str) -> list[str]:
    """The generator's own rows, header first, without touching the worktree."""
    import tempfile

    with tempfile.TemporaryDirectory() as directory:
        fresh_path = Path(directory) / f"{surface}.tsv"
        generate_surface_tsv(surface, fresh_path)
        return fresh_path.read_text(encoding="utf-8").splitlines()


def merge_line(generated: str, committed: str) -> str:
    """One row: the generator owns the columns it emits, the surface the rest.

    The Slint matrix carries six columns the generator does not produce
    (`scroll`, `mascot_frame`, `mascot_millis`, `sidebar_expansion`,
    `interaction`, `locale`); those belong to the surface's capture path. When
    the generator's own leading columns match, the committed line is kept
    verbatim; when they do not, the generator's columns win and the surface's
    trailing columns ride along, so a page change never silently drops an
    interaction or a locale.
    """
    generated_fields = generated.split("\t")
    committed_fields = committed.split("\t")
    if committed_fields[: len(generated_fields)] == generated_fields:
        return committed
    return "\t".join(generated_fields + committed_fields[len(generated_fields) :])


def merge_rows(fresh: list[str], committed: list[str]) -> tuple[list[str], int]:
    """Generated rows in generated order, surface-owned rows where they were.

    A surface-owned row is any committed row the generator does not emit. It is
    anchored to the generated row it follows in the committed file (or to the
    header when it comes first), so regenerating reproduces the committed file
    byte for byte and can never delete or reorder one. Anchoring is not
    cosmetic: twelve of the Slint rows sit in the middle of the generated block,
    and a rule that only kept a trailing tail silently deleted them.
    """
    generated_names = {line.split("\t")[0] for line in fresh[1:]}
    committed_by_name: dict[str, str] = {}
    anchored: dict[str, list[str]] = {}
    anchor = fresh[0].split("\t")[0]
    for line in committed[1:]:
        if not line.strip():
            continue
        name = line.split("\t")[0]
        if name in generated_names:
            committed_by_name.setdefault(name, line)
            anchor = name
            continue
        anchored.setdefault(anchor, []).append(line)
    merged = [
        merge_line(fresh[0], committed[0])
        if committed and committed[0].split("\t")[0] == fresh[0].split("\t")[0]
        else fresh[0]
    ]
    merged.extend(anchored.get(fresh[0].split("\t")[0], []))
    for line in fresh[1:]:
        name = line.split("\t")[0]
        merged.append(merge_line(line, committed_by_name[name]) if name in committed_by_name else line)
        merged.extend(anchored.get(name, []))
    kept = sum(len(rows) for rows in anchored.values())
    return merged, kept


def write_surface_tsv(surface: str, out_path: Path) -> None:
    """Write one surface's matrix, preserving the rows the surface owns."""
    fresh = generated_rows(surface)
    committed = (
        out_path.read_text(encoding="utf-8").splitlines() if out_path.is_file() else []
    )
    merged, kept = merge_rows(fresh, committed)
    out_path.write_text("".join(f"{line}\n" for line in merged), encoding="utf-8")
    print(
        f"[{surface}] wrote {len(fresh) - 1} generated scenario(s)"
        + (f", kept {kept} surface-owned row(s)" if kept else "")
        + f" to {out_path.relative_to(ROOT)}"
    )


def matrix_findings(surface: str) -> list[str]:
    """Every generated row must be present in the matrix, in generated order.

    Surface-owned rows are the surface's business, so they are preserved rather
    than judged here; a capture row that nobody produces is caught by the
    receipt freshness guard, which compares the published manifest with the
    matrix that actually ran.
    """
    fresh = generated_rows(surface)
    path = ROOT / CANONICAL_MATRIX[surface]
    if not path.is_file():
        return [f"{path.relative_to(ROOT)} is missing"]
    committed = path.read_text(encoding="utf-8").splitlines()
    if not committed:
        return [f"{path.relative_to(ROOT)} is empty"]
    if committed[0].split("\t")[: len(fresh[0].split("\t"))] != fresh[0].split("\t"):
        return [
            f"{path.relative_to(ROOT)} header is {committed[0]!r}, generator writes {fresh[0]!r}"
        ]
    names = [row.split("\t")[0] for row in committed[1:]]
    if len(names) != len(set(names)):
        return [f"{path.relative_to(ROOT)} duplicate scenario name"]
    findings: list[str] = []
    position = 1
    for line in fresh[1:]:
        name = line.split("\t")[0]
        while position < len(committed) and committed[position].split("\t")[0] != name:
            position += 1
        if position >= len(committed):
            findings.append(
                f"{path.relative_to(ROOT)} is missing or reorders the generated row {name!r}"
            )
            return findings
        if committed[position] != merge_line(line, committed[position]):
            findings.append(
                f"{path.relative_to(ROOT)} row {name!r} reads {committed[position]!r}, "
                f"generator writes {line!r}"
            )
        position += 1
    return findings





def selected_surfaces(argv: list[str]) -> list[str]:
    chosen = [arg.split("=", 1)[1] for arg in argv if arg.startswith("--surface=")]
    if not chosen:
        return list(SURFACES)
    unknown = [name for name in chosen if name not in SURFACES]
    if unknown:
        raise SystemExit(f"unknown surface(s): {', '.join(unknown)}")
    return chosen


if __name__ == "__main__":
    surfaces = selected_surfaces(sys.argv)
    if "--check" in sys.argv:
        # The generated matrices are committed artifacts. This mode regenerates
        # them in memory and compares, so a hand edit that drops, reorders or
        # rewrites a generated row cannot pass unnoticed.
        failures = [
            finding for surface in surfaces for finding in matrix_findings(surface)
        ]
        for failure in failures:
            print(f"generate_unified_matrix: {failure}", file=sys.stderr)
        if failures:
            sys.exit(1)
        print(
            "generate_unified_matrix: every generated row is present in order for "
            + ", ".join(surfaces)
        )
        sys.exit(0)

    for surface in surfaces:
        write_surface_tsv(surface, ROOT / CANONICAL_MATRIX[surface])
