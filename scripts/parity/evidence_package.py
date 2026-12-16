#!/usr/bin/env python3
"""The smallest evidence bundle that proves an acceptance run without shipping pixels.

One acceptance run writes about 1.8 MB of JSON plus a few hundred megabytes of
PNGs under ``.evidence/``, and ``.evidence/`` is git-ignored except for the four
tracked corpus indexes. That split is exactly why the 59/59 certification could
not be reproduced from a checkout: the conclusions and the frame digests lived
only in an ignored tree, so CI could read neither.

This tool freezes one run into a small, diffable, recomputable package under
``.evidence/packages/<run-id>/``:

* ``package.json`` — run identity (commit, capture fingerprints, tool versions),
  the digests of every tracked input the verdicts are derived from, and the
  conclusions (per-surface cells, pairs, registry ready/implemented/pending).
* ``frames.tsv`` — one row per ``(business, surface, viewport)``: status, frame
  path and its SHA-256. **Never the PNG bytes.**
* ``pairs.tsv`` — one row per ``(business, surface)``: the conclusion plus the
  registry status and the digests the registry itself cites.

``--verify`` re-derives the conclusions from ``frames.tsv`` alone, then proves
each certified frame twice over when it can: by recomputing the pixels (a
developer tree) and by reading the tracked corpus index that names the same
scenario (a CI checkout). Frames missing, digests disagreeing, a conclusion the
tables deny, a tracked input that moved after packaging, an expired package or a
new HEAD all exit non-zero. A tree with no packages at all is the third outcome
(``SKIP_EXIT_CODE``) and never a green.
"""
from __future__ import annotations

import argparse
import csv
import contextlib
import hashlib
import json
import io
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from datetime import datetime, timezone

PARITY_DIR = pathlib.Path(__file__).resolve().parent
ROOT = PARITY_DIR.parents[1]
sys.path.insert(0, str(PARITY_DIR))
sys.path.insert(0, str(ROOT / "scripts" / "quality"))

from surface_catalogue import PRODUCT_LINE
from corpus_layout import INDEX_NAME, CURRENT_CORPORA  # noqa: E402
from manifest_references import parse_citation  # noqa: E402
from structure_gate_ownership import SKIP_EXIT_CODE  # noqa: E402

SCHEMA_VERSION = 1
PACKAGE_KIND = "musicfrog-evidence-package"
PACKAGE_NAME = "package.json"
FRAMES_NAME = "frames.tsv"
PAIRS_NAME = "pairs.tsv"
PACKAGES_DIR = pathlib.Path(".evidence/packages")

# The two cell states `accept_surface_interactions.py` writes. A package never
# invents a third one, and a state is a fact of the run, not of this tool.
CELL_CERTIFIED = "certified"
CELL_UNCERTIFIED = "uncertified"
STATUSES = (CELL_CERTIFIED, CELL_UNCERTIFIED)
VIEWPORTS = ("standard", "compact")

REGISTRY = pathlib.Path("scripts/parity/cross_surface_manifest.tsv")
EVIDENCE = pathlib.Path("scripts/parity/feature_evidence.tsv")

# How old a package may be and still be called current. The tracked evidence
# inputs of this repository moved every 0.36 days at the median and 6.6 days at
# their slowest over the last twelve months, so 14 days is already twice the
# slowest real batch: past that horizon a bundle is a museum piece, not a receipt.
MAX_AGE_DAYS = 14

FRAME_FIELDS = ("feature_id", "surface", "viewport", "status", "image", "sha256",
                "build_id", "changed_pixels", "noise_pixels", "reason")
PAIR_FIELDS = ("feature_id", "surface", "status", "registry_status",
               "registry_standard_sha256", "registry_compact_sha256")

SHA256_RE = re.compile(r"^[0-9a-f]{64}$")


def sha256(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def iso(moment: datetime) -> str:
    return moment.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def parse_iso(value: str) -> datetime:
    return datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)


def read_tsv(path: pathlib.Path, fields: tuple[str, ...]) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if tuple(reader.fieldnames or ()) != fields:
            raise ValueError(f"{path}: expected columns {fields}")
        return [{field: (row.get(field) or "") for field in fields} for row in reader]


def write_tsv(path: pathlib.Path, fields: tuple[str, ...],
              rows: list[dict[str, str]]) -> None:
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, delimiter="\t",
                                lineterminator="\n", extrasaction="ignore")
        writer.writeheader()
        for row in rows:
            writer.writerow({field: str(row.get(field, "")) for field in fields})


def git(repo_root: pathlib.Path, *args: str) -> str:
    completed = subprocess.run(["git", *args], cwd=repo_root, capture_output=True, text=True)
    return completed.stdout.strip() if completed.returncode == 0 else ""


def commit_state(repo_root: pathlib.Path, recorded: str) -> str:
    """Where the packaged commit sits relative to this checkout.

    Freshness binds to the evidence, not to whichever unrelated file was last
    touched: that is the standing rule of ``receipt-freshness-guard.py``, and a
    stricter copy of "is the tree current" here would contradict it. So the
    commit answers one question only - was this package made from this history?
    ``current`` and ``ancestor`` say yes (the tracked-input digests then decide
    whether the verdicts moved); ``diverged`` and ``missing`` say the package
    came from somewhere else and cannot be trusted here.
    """
    head = git(repo_root, "rev-parse", "HEAD")
    if not head or not recorded:
        return "unknown"
    if recorded == head:
        return "current"
    if not knows_commit(repo_root, recorded):
        return "missing"
    completed = subprocess.run(["git", "merge-base", "--is-ancestor", recorded, head],
                               cwd=repo_root, capture_output=True, text=True)
    return "ancestor" if completed.returncode == 0 else "diverged"


def knows_commit(repo_root: pathlib.Path, revision: str) -> bool:
    return subprocess.run(["git", "cat-file", "-e", f"{revision}^{{commit}}"],
                          cwd=repo_root, capture_output=True, text=True).returncode == 0


class TrackedInput:
    """One tracked evidence input as the two trees can actually see it.

    A developer tree and a CI checkout of the same commit can disagree about a
    file that someone edited and has not committed yet. Binding a package to the
    copy on disk would make it green here and red in CI; binding it to nothing
    would make it red here and green there. Both are the inverse of truth this
    repository already refuses for pixel legs, so one rule applies everywhere:
    **the committed bytes are the evidence.** `text` is what every re-derivation
    reads, and an uncommitted edit is reported as a note, never as a verdict.
    """

    def __init__(self, repo_root: pathlib.Path, relative: pathlib.Path) -> None:
        self.relative = relative
        self.path = repo_root / relative
        head = git(repo_root, "rev-parse", "HEAD")
        completed = subprocess.run(["git", "show", f"{head}:{relative.as_posix()}"],
                                   cwd=repo_root, capture_output=True)
        if head and completed.returncode == 0:
            self.committed_bytes = completed.stdout
            self.committed_sha256 = hashlib.sha256(self.committed_bytes).hexdigest()
            self.text = self.committed_bytes.decode("utf-8")
        else:
            self.committed_bytes = b""
            self.committed_sha256 = ""
            if not self.path.is_file():
                raise ValueError(f"{self.path}: the evidence input is neither tracked nor present")
            self.text = self.path.read_text(encoding="utf-8")
        self.worktree_sha256 = (hashlib.sha256(self.path.read_bytes()).hexdigest()
                                if self.path.is_file() else "")

    @property
    def tracked(self) -> bool:
        return bool(self.committed_sha256)

    def digest(self) -> str:
        """The identity a package binds: committed bytes whenever they exist."""
        return self.committed_sha256 or self.worktree_sha256

    def matches(self, recorded: str) -> bool:
        return recorded == self.digest()

    def uncommitted(self) -> bool:
        """True when this tree holds an edit the evidence cannot speak for."""
        return bool(self.committed_sha256) and self.worktree_sha256 != self.committed_sha256

    def describe(self, recorded: str) -> str:
        return (f"{self.digest()[:16] or '(unreadable)'}… now on record vs packaged "
                f"{recorded[:16]}… (committed {self.committed_sha256[:16] or '-'}…, worktree "
                f"{self.worktree_sha256[:16] or '-'})")


def input_text(repo_root: pathlib.Path, relative: pathlib.Path) -> str:
    return TrackedInput(repo_root, relative).text


def key_values(path: pathlib.Path) -> dict[str, str]:
    """Read one ``key=value`` capture metadata file; absence is an empty fact set."""
    if not path.is_file():
        return {}
    state: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep:
            state[key.strip()] = value.strip()
    return state


def corpus_index(repo_root: pathlib.Path, surface: str) -> tuple[pathlib.Path, dict[str, dict[str, str]]]:
    """The committed index of one surface: the receipts a CI checkout can still read."""
    relative = CURRENT_CORPORA[surface] / INDEX_NAME
    path = repo_root / relative
    rows: dict[str, dict[str, str]] = {}
    try:
        text = input_text(repo_root, relative)
    except ValueError:
        return path, rows
    for row in csv.DictReader(io.StringIO(text), delimiter="\t"):
        if row.get("scenario"):
            rows[row["scenario"]] = row
    return path, rows


def registry_rows(repo_root: pathlib.Path) -> list[dict[str, str]]:
    path = repo_root / REGISTRY
    reader = csv.DictReader(io.StringIO(input_text(repo_root, REGISTRY)), delimiter="\t")
    fields = tuple(reader.fieldnames or ())
    if not fields:
        raise ValueError(f"{path}: registry has no columns")
    return [{field: (row.get(field) or "") for field in fields} for row in reader]


# ------------------------------------------------------------------ build
def frame_rows(report: dict) -> list[dict[str, str]]:
    rows = []
    for cell in report["cells"]:
        status = cell["status"] if cell["status"] in STATUSES else CELL_UNCERTIFIED
        rows.append({
            "feature_id": cell["feature_id"],
            "surface": cell["surface"],
            "viewport": cell["viewport"],
            "status": status,
            "image": cell.get("image") or "-",
            "sha256": cell.get("sha256") or "-",
            "build_id": cell.get("build_id") or "-",
            "changed_pixels": str(cell.get("changed_pixels", 0)),
            "noise_pixels": str(cell.get("noise_pixels", 0)),
            "reason": (cell.get("reason") or "-").replace("\t", " ").replace("\n", " "),
        })
    return sorted(rows, key=lambda row: (row["feature_id"], row["surface"], row["viewport"]))


def pair_rows(report: dict, registry: dict[tuple[str, str], dict[str, str]]) -> list[dict[str, str]]:
    rows = []
    for key, pair in report["pairs"].items():
        feature, _, surface = key.partition("/")
        entry = registry.get((feature, surface), {})
        citation = parse_citation(entry.get("reason", ""))
        rows.append({
            "feature_id": feature,
            "surface": surface,
            "status": pair["status"] if pair["status"] in STATUSES else CELL_UNCERTIFIED,
            "registry_status": entry.get("status", "absent"),
            "registry_standard_sha256": citation.standard if citation else "-",
            "registry_compact_sha256": citation.compact if citation else "-",
        })
    return sorted(rows, key=lambda row: (row["feature_id"], row["surface"]))


def derived_counts(frames: list[dict[str, str]], pairs: list[dict[str, str]]) -> dict:
    """The verdict numbers that follow from the tables alone - no authored copy."""
    per_surface: dict[str, dict[str, int]] = {}
    for surface in sorted({row["surface"] for row in frames}):
        cells = [row for row in frames if row["surface"] == surface]
        surface_pairs = [row for row in pairs if row["surface"] == surface]
        per_surface[surface] = {
            "cells": len(cells),
            "cells_certified": sum(row["status"] == CELL_CERTIFIED for row in cells),
            "cells_uncertified": sum(row["status"] != CELL_CERTIFIED for row in cells),
            "pairs": len(surface_pairs),
            "pairs_certified": sum(row["status"] == CELL_CERTIFIED for row in surface_pairs),
            "pairs_uncertified": sum(row["status"] != CELL_CERTIFIED for row in surface_pairs),
            # The registry's own words about the same businesses: a package can
            # never claim more than the registry it cites.
            "registry_ready": sum(row["registry_status"] == "ready" for row in surface_pairs),
            "registry_implemented": sum(row["registry_status"] == "implemented"
                                        for row in surface_pairs),
            "registry_pending": sum(row["registry_status"] in {"pending", "absent"}
                                    for row in surface_pairs),
        }
    return {
        "surfaces": sorted({row["surface"] for row in frames}),
        "cells": len(frames),
        "cells_certified": sum(row["status"] == CELL_CERTIFIED for row in frames),
        "cells_uncertified": sum(row["status"] != CELL_CERTIFIED for row in frames),
        "pairs": len(pairs),
        "pairs_certified": sum(row["status"] == CELL_CERTIFIED for row in pairs),
        "pairs_uncertified": sum(row["status"] != CELL_CERTIFIED for row in pairs),
        "per_surface": per_surface,
    }


def conclusions(frames: list[dict[str, str]], pairs: list[dict[str, str]],
                report: dict) -> dict:
    """The block written into package.json: derived counts plus the run's scope facts."""
    counts = derived_counts(frames, pairs)
    counts.update({
        "anchor_only_features": sorted(report.get("anchor_only_features", [])),
        "not_certifiable_surfaces": sorted(report.get("not_certifiable_surfaces", {})),
        "source_coherence": report.get("source_coherence", []),
    })
    return counts


def capture_facts(repo_root: pathlib.Path, report: dict) -> dict:
    """What the capture stack itself recorded, read from its own metadata."""
    facts = {}
    for surface, state in sorted(report.get("capture_runs", {}).items()):
        relative = state.get("run") or ""
        entry = {"status": state.get("status", "unknown"), "run": relative or "-",
                 "scenarios": state.get("scenarios", 0),
                 "failed_scenarios": sorted(state.get("failed_scenarios", []))}
        run_dir = repo_root / relative if relative else None
        metadata = run_dir / "capture-metadata.txt" if run_dir else None
        if metadata and metadata.is_file():
            recorded = key_values(metadata)
            entry.update({
                "captured_at": recorded.get("captured_at", "-"),
                "capture_git_head": recorded.get("git_head", "-"),
                "capture_worktree": recorded.get("worktree", "-"),
                "capture_source_fingerprint": recorded.get("source_fingerprint", "-"),
                "binary_sha256": recorded.get("binary_sha256", "-"),
                "build_id": pathlib.Path(recorded.get("binary", "-")).parent.name,
                "capture_command": recorded.get("command", "-"),
                "rust": recorded.get("rust", "-"),
                "compositor": recorded.get("niri", "-"),
                "capture_metadata_sha256": sha256(metadata),
            })
            manifest = run_dir / "capture-manifest.tsv"
            if manifest.is_file():
                entry["capture_manifest_sha256"] = sha256(manifest)
        facts[surface] = entry
    return facts


def input_digests(repo_root: pathlib.Path, surfaces: list[str]) -> list[dict]:
    """The tracked files the verdicts are derived from, so drift is nameable."""
    paths = [REGISTRY, EVIDENCE] + [CURRENT_CORPORA[surface] / INDEX_NAME
                                    for surface in surfaces
                                    if surface in CURRENT_CORPORA]
    inputs = []
    for relative in paths:
        if not (repo_root / relative).is_file() and not git(repo_root, "hash-object", "-t", "blob",
                                                            "--", relative.as_posix()):
            continue
        tracked = TrackedInput(repo_root, relative)
        rows = list(csv.DictReader(io.StringIO(tracked.text), delimiter="\t"))
        # Bind the committed identity when it exists; verify accepts either
        # identity so the producing tree and a CI checkout reach one verdict.
        inputs.append({"path": relative.as_posix(), "sha256": tracked.digest(),
                       "tracked": tracked.tracked, "rows": len(rows),
                       "rows_ok": sum(row.get("status") in {"ok", "ready", "anchored"}
                                      for row in rows if row.get("status"))})
    return inputs


def tool_versions(repo_root: pathlib.Path) -> dict:
    tools = {"python": sys.version.split()[0], "git": git(repo_root, "--version"),
             "packager_sha256": sha256(pathlib.Path(__file__).resolve()), "producers": {}}
    for name in ("accept_surface_interactions.py", "visual_receipts.py",
                 "interaction_delta.py", "manifest_references.py", "corpus_layout.py"):
        path = PARITY_DIR / name
        if path.is_file():
            tools["producers"][name] = sha256(path)
    return tools


def build_package(run: pathlib.Path, out: pathlib.Path, repo_root: pathlib.Path,
                  moment: datetime | None = None) -> dict:
    run = run.resolve()
    certification = run / "certification.json"
    if not certification.is_file():
        raise ValueError(f"{run}: not an acceptance run (no certification.json)")
    report = json.loads(certification.read_text(encoding="utf-8"))
    if report.get("product_line") != PRODUCT_LINE or not set(report["surfaces"]) <= set(CURRENT_CORPORA):
        raise ValueError("archived certification cannot establish current parity")
    if "cells" not in report or "pairs" not in report:
        raise ValueError(f"{certification}: the run holds no per-cell verdicts to package")
    moment = moment or datetime.now(timezone.utc)
    registry = {(row["feature_id"], row["surface"]): row for row in registry_rows(repo_root)}
    frames = frame_rows(report)
    # A package is a claim that CI can reproduce. Refuse to freeze a run whose
    # certified frames no longer match the committed corpus index: that is an
    # obsolete run, and packaging it would only move the same red from build
    # time into verify time.
    indexes = {surface: corpus_index(repo_root, surface)[1]
               for surface in {row["surface"] for row in frames}}
    for row in frames:
        if row["status"] != CELL_CERTIFIED:
            continue
        scenario = f"{row['feature_id']}-{row['viewport']}"
        entry = indexes[row["surface"]].get(scenario)
        if entry is None or entry.get("status") != "ok" or entry.get("sha256") != row["sha256"]:
            raise ValueError(
                f"{run.name}: {scenario} ({row['surface']}) is certified at "
                f"{row['sha256'][:16]}… but the committed corpus index does not "
                "publish that receipt; commit the matching corpus/index first, or "
                "re-run acceptance on a frozen tree (REL-0788) and package that run")
    pairs = pair_rows(report, registry)
    surfaces = sorted({row["surface"] for row in frames})
    captures = capture_facts(repo_root, report)
    coherence = report.get("source_coherence", [])
    # The tree the behaviour anchors ran against. `finalize()` already recorded it
    # when the two disagreed; when they did not, the capture fingerprint *is* it.
    tree_fingerprints = {surface: captures[surface].get("capture_source_fingerprint", "-")
                         for surface in captures}
    for entry in coherence:
        if entry.get("surface") in tree_fingerprints:
            tree_fingerprints[entry["surface"]] = entry.get("tree_source_fingerprint", "-")
    selection = run / "selection.json"
    package = {
        "schema_version": SCHEMA_VERSION,
        "product_line": PRODUCT_LINE,
        "kind": PACKAGE_KIND,
        "run_id": run.name,
        "source_run": run.relative_to(repo_root).as_posix() if run.is_relative_to(repo_root) else str(run),
        "generated_at": iso(moment),
        "identity": {
            "packaging_git_head": git(repo_root, "rev-parse", "HEAD"),
            "packaging_worktree": "dirty" if git(repo_root, "status", "--porcelain") else "clean",
            "capture_git_heads": sorted({str(entry["capture_git_head"]) for entry in captures.values()}),
            "capture_source_fingerprints": {
                surface: str(entry.get("capture_source_fingerprint", "-"))
                for surface, entry in sorted(captures.items())},
            "tree_source_fingerprints": dict(sorted(tree_fingerprints.items())),
            "product_builds": {surface: str(entry.get("build_id", "-"))
                               for surface, entry in sorted(captures.items())},
        },
        "tools": tool_versions(repo_root),
        "captures": captures,
        "inputs": input_digests(repo_root, surfaces),
        "selection": json.loads(selection.read_text(encoding="utf-8")) if selection.is_file() else {},
        "conclusions": conclusions(frames, pairs, report),
        "commands": {"capture": {surface: str(entry.get("capture_command", "-"))
                                 for surface, entry in sorted(captures.items())},
                     "packaged_by": "python3 scripts/parity/evidence_package.py --build --run "
                                    f"{package_run_argument(run, repo_root)} --out <package-dir>"},
    }
    out.mkdir(parents=True, exist_ok=True)
    (out / PACKAGE_NAME).write_text(json.dumps(package, indent=2, sort_keys=True) + "\n",
                                    encoding="utf-8")
    write_tsv(out / FRAMES_NAME, FRAME_FIELDS, frames)
    write_tsv(out / PAIRS_NAME, PAIR_FIELDS, pairs)
    return package


def package_run_argument(run: pathlib.Path, repo_root: pathlib.Path) -> str:
    return run.relative_to(repo_root).as_posix() if run.is_relative_to(repo_root) else str(run)


# ----------------------------------------------------------------- verify
def belongs_to_archived_catalogue(directory: pathlib.Path) -> bool:
    """Recognize the old, unversioned three-product format, not a damaged new one."""
    try:
        package = json.loads((directory / PACKAGE_NAME).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False  # Let the verifier diagnose the malformed package.
    return (isinstance(package, dict) and package.get("kind") == PACKAGE_KIND
            and package.get("schema_version") == 1 and "product_line" not in package
            and isinstance(package.get("captures"), dict)
            and set(package["captures"]) == {"iced", "bevy", "slint"})


def verify_packages(target: pathlib.Path, repo_root: pathlib.Path, max_age_days: int,
                    as_of: str | None, require_coverage: bool = False) -> int:
    target = target.resolve()
    if not target.is_dir():
        if require_coverage:
            print(f"evidence packages FAILED: {target.relative_to(repo_root)} is missing and "
                  "release coverage was required")
            return 1
        print(f"evidence packages skipped: {target.relative_to(repo_root)} is not in this tree")
        return SKIP_EXIT_CODE
    packages = ([target] if (target / PACKAGE_NAME).is_file()
                else sorted(path.parent for path in target.glob(f"*/{PACKAGE_NAME}")))
    if not (target / PACKAGE_NAME).is_file():
        archives = [package for package in packages if belongs_to_archived_catalogue(package)]
        if archives:
            print(f"evidence packages: {len(archives)} archived, excluded from {PRODUCT_LINE} coverage")
            packages = [package for package in packages if package not in archives]
    if not packages:
        if require_coverage:
            print(f"evidence packages FAILED: no {PACKAGE_NAME} under "
                  f"{target.relative_to(repo_root)} and release coverage was required")
            return 1
        print(f"evidence packages skipped: no current {PRODUCT_LINE} package under "
              f"{target.relative_to(repo_root)}; archived evidence is not revalidation")
        return SKIP_EXIT_CODE
    moment = parse_iso(as_of) if as_of else datetime.now(timezone.utc)
    problems: list[str] = []
    for package_dir in packages:
        problems.extend(verify_package(package_dir, repo_root, max_age_days, moment))
    if require_coverage:
        problems.extend(release_coverage_problems(packages, repo_root))
    if problems:
        for problem in problems:
            print(f"evidence package: {problem}", file=sys.stderr)
        print(f"evidence packages: {len(packages)} package(s), {len(problems)} problem(s)",
              file=sys.stderr)
        return 1
    print(f"evidence packages: {len(packages)} package(s) verified against {repo_root}")
    return 0


def release_coverage_problems(packages: list[pathlib.Path], repo_root: pathlib.Path) -> list[str]:
    """A release certification must rest on receipts, so absence is a failure here.

    The structure-gate leg keeps the honest skip: a checkout that has not
    packaged anything yet judges nothing. This mode is for the tag-gated parity
    workflow, where "we are about to ship" *is* the claim, and the claim needs
    every registry `ready` business/surface cell to sit in some verified package.
    """
    problems: list[str] = []
    covered: set[tuple[str, str]] = set()
    for package_dir in packages:
        pairs_path = package_dir / PAIRS_NAME
        if not pairs_path.is_file():
            continue
        try:
            rows = read_tsv(pairs_path, PAIR_FIELDS)
        except ValueError:
            continue
        covered.update((row["feature_id"], row["surface"]) for row in rows
                       if row["status"] == CELL_CERTIFIED)
    missing = sorted((row["feature_id"], row["surface"]) for row in registry_rows(repo_root)
                     if row["status"] == "ready" and (row["feature_id"], row["surface"]) not in covered)
    for feature, surface in missing:
        problems.append(f"release coverage: {feature}/{surface} is registry `ready` but no "
                        "certified package carries it")
    return problems


def verify_package(package_dir: pathlib.Path, repo_root: pathlib.Path,
                   max_age_days: int, moment: datetime) -> list[str]:
    label = package_dir.name
    path = package_dir / PACKAGE_NAME
    if not path.is_file():
        return [f"{label}: {PACKAGE_NAME} is missing"]
    try:
        package = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        return [f"{label}: {PACKAGE_NAME} cannot be read: {error}"]
    if not isinstance(package, dict):
        return [f"{label}: malformed evidence package"]
    if package.get("kind") != PACKAGE_KIND:
        return [f"{label}: not an evidence package (kind={package.get('kind')!r})"]
    if package.get("product_line") != PRODUCT_LINE:
        return [f"{label}: archived product line cannot certify current parity"]
    if package.get("schema_version") != SCHEMA_VERSION:
        return [f"{label}: unsupported schema_version {package.get('schema_version')!r}"]
    frames_path = package_dir / FRAMES_NAME
    if not frames_path.is_file():
        return [f"{label}: {FRAMES_NAME} is missing"]
    try:
        frames = read_tsv(frames_path, FRAME_FIELDS)
        pairs = read_tsv(package_dir / PAIRS_NAME, PAIR_FIELDS) \
            if (package_dir / PAIRS_NAME).is_file() else []
    except (OSError, ValueError) as error:
        return [f"{label}: {error}"]

    problems = check_conclusions(label, package, frames, pairs)
    problems.extend(check_frames_against_pixels(label, frames, repo_root))
    problems.extend(check_against_registry(label, pairs, frames, repo_root))
    problems.extend(check_freshness(label, package, repo_root, max_age_days, moment))
    for note in input_notes(package, repo_root):
        print(f"evidence package {label}: note: {note}")
    source = pathlib.Path(package.get("source_run", ""))
    run_report = source / "certification.json" if source.is_absolute() \
        else repo_root / source / "certification.json"
    if run_report.is_file():
        report = json.loads(run_report.read_text(encoding="utf-8"))
        problems.extend(check_against_run(label, report, frames))

    state = package.get("conclusions", {})
    surfaces = state.get("per_surface", {})
    summary = ", ".join(f"{surface} {entry['pairs_certified']}/{entry['pairs']} pairs "
                        f"{entry['cells_certified']}/{entry['cells']} cells"
                        for surface, entry in sorted(surfaces.items()))
    print(f"evidence package {label}: {summary or 'no surface'}")
    return problems


def check_conclusions(label: str, package: dict, frames: list[dict[str, str]],
                      pairs: list[dict[str, str]]) -> list[str]:
    """The declared numbers must be what these tables say, not what someone wrote down."""
    problems: list[str] = []
    declared = package.get("conclusions", {})
    derived = derived_counts(frames, pairs)
    for field in ("cells", "cells_certified", "pairs", "pairs_certified"):
        if declared.get(field) != derived[field]:
            problems.append(f"{label}: {field} is {declared.get(field)} in the package but "
                            f"{derived[field]} in the shipped tables")
    for surface, want in sorted(declared.get("per_surface", {}).items()):
        got = derived["per_surface"].get(surface, {})
        for field in ("cells", "cells_certified", "pairs", "pairs_certified", "registry_ready"):
            if want.get(field) != got.get(field):
                problems.append(f"{label}/{surface}: {field} is {want.get(field)} in the package "
                                f"but {got.get(field)} follows from the tables")
    for row in pairs:
        cells = [frame for frame in frames if frame["feature_id"] == row["feature_id"]
                 and frame["surface"] == row["surface"]]
        certified = sum(cell["status"] == CELL_CERTIFIED for cell in cells)
        if row["status"] == CELL_CERTIFIED and certified < len(VIEWPORTS):
            problems.append(f"{label}: {row['feature_id']}/{row['surface']} is certified with only "
                            f"{certified} of {len(VIEWPORTS)} viewports certified")
        if row["status"] != CELL_CERTIFIED and certified == len(VIEWPORTS):
            problems.append(f"{label}: {row['feature_id']}/{row['surface']} is uncertified while "
                            "both of its viewports are certified")
    for row in frames:
        if row["status"] != CELL_CERTIFIED and row["reason"] in ("", "-"):
            problems.append(f"{label}: uncertified {row['feature_id']}/{row['surface']}/"
                            f"{row['viewport']} states no reason")
    return problems


def check_frames_against_pixels(label: str, frames: list[dict[str, str]],
                                repo_root: pathlib.Path) -> list[str]:
    """Prove every certified frame: committed index for the claim, local bytes too.

    The durable half of the proof is the **committed corpus index**: PNG bytes are
    git-ignored, so the index is what says "this receipt is the one the repository
    publishes", and it is all a CI checkout can recompute. A row that is absent,
    not `ok`, or carries another digest is a finding in every tree.

    When the run's own pixels are on disk they are checked as well, and a mismatch
    is a finding there too: the capture then contradicts the package made from it.
    That direction only ever adds failures a developer sees before CI does, never a
    passing CI would miss, and the published corpus's own pixel/index integrity
    stays owned by `capture-corpus-integrity-guard.py`.
    """
    problems: list[str] = []
    indexes: dict[str, dict[str, dict[str, str]]] = {}
    for row in frames:
        if row["status"] != CELL_CERTIFIED:
            continue
        scenario = f"{row['feature_id']}-{row['viewport']}"
        if not SHA256_RE.match(row["sha256"]):
            problems.append(f"{label}: {scenario} ({row['surface']}) is certified without a frame "
                            f"digest ({row['sha256']!r})")
            continue
        if row["surface"] not in indexes:
            indexes[row["surface"]] = corpus_index(repo_root, row["surface"])[1]
        entry = indexes[row["surface"]].get(scenario)
        if entry is None:
            problems.append(f"{label}: {scenario} ({row['surface']}) is certified at "
                            f"{row['sha256'][:16]}… but the committed corpus index has no such row")
        elif entry.get("status") != "ok":
            problems.append(f"{label}: indexed frame {scenario} is {entry.get('status')!r}, not ok")
        elif entry.get("sha256") != row["sha256"]:
            problems.append(f"{label}: indexed frame {scenario} hashes to "
                            f"{entry.get('sha256', '')[:16]}… but the package records "
                            f"{row['sha256'][:16]}…")
        image = repo_root / row["image"]
        if image.is_file():
            actual = sha256(image)
            if actual != row["sha256"]:
                problems.append(f"{label}: {row['image']} hashes to {actual[:16]}… but the package "
                                f"records {row['sha256'][:16]}…")
    return problems


def check_against_registry(label: str, pairs: list[dict[str, str]], frames: list[dict[str, str]],
                           repo_root: pathlib.Path) -> list[str]:
    """A package may not claim more than the registry it cites, nor cite stale digests."""
    problems: list[str] = []
    registry = {(row["feature_id"], row["surface"]): row for row in registry_rows(repo_root)}
    for row in pairs:
        key = (row["feature_id"], row["surface"])
        entry = registry.get(key)
        if entry is None:
            problems.append(f"{label}: {row['feature_id']}/{row['surface']} is not in the parity registry")
            continue
        if entry["status"] != row["registry_status"]:
            problems.append(f"{label}: {row['feature_id']}/{row['surface']} registry status is "
                            f"{entry['status']!r} but the package records {row['registry_status']!r}")
        if entry["status"] == "ready" and row["status"] != CELL_CERTIFIED:
            problems.append(f"{label}: the registry says {row['feature_id']}/{row['surface']} is ready "
                            "while the package certifies it as "
                            f"{row['status']}; one of the two is stale")
        citation = parse_citation(entry.get("reason", ""))
        if not citation:
            continue
        for viewport in VIEWPORTS:
            cell = next((frame for frame in frames if frame["feature_id"] == row["feature_id"]
                         and frame["surface"] == row["surface"]
                         and frame["viewport"] == viewport), None)
            cited = citation.standard if viewport == "standard" else citation.compact
            recorded = row[f"registry_{viewport}_sha256"]
            if recorded != cited:
                problems.append(f"{label}: {row['feature_id']}/{row['surface']}/{viewport} cites "
                                f"{recorded[:16]}… but the registry says {cited[:16]}…")
            if cell and cell["status"] == CELL_CERTIFIED and cell["sha256"] != cited:
                problems.append(f"{label}: {row['feature_id']}/{row['surface']}/{viewport} frame is "
                                f"{cell['sha256'][:16]}… while the registry cites {cited[:16]}…")
    return problems


def check_against_run(label: str, report: dict, frames: list[dict[str, str]]) -> list[str]:
    """When the run directory is still here, the package must match it cell for cell."""
    problems: list[str] = []
    run_cells = {(cell["feature_id"], cell["surface"], cell["viewport"]): cell
                 for cell in report.get("cells", [])}
    for row in frames:
        key = (row["feature_id"], row["surface"], row["viewport"])
        cell = run_cells.get(key)
        if cell is None:
            problems.append(f"{label}: {'/'.join(key)} is in the package but not in the run report")
        elif cell["status"] != row["status"]:
            problems.append(f"{label}: {'/'.join(key)} is {row['status']} in the package but "
                            f"{cell['status']} in the run report")
    return problems


def check_freshness(label: str, package: dict, repo_root: pathlib.Path,
                    max_age_days: int, moment: datetime) -> list[str]:
    problems: list[str] = []
    for entry in package.get("inputs", []):
        # One identity rule: the bytes a re-derivation reads are the bytes the
        # package binds, so the producing tree and a CI checkout reach one verdict.
        try:
            tracked = TrackedInput(repo_root, pathlib.Path(entry["path"]))
        except (ValueError, UnicodeDecodeError) as error:
            problems.append(f"{label}: {error}")
            continue
        if not tracked.matches(entry["sha256"]):
            problems.append(f"{label}: {entry['path']} moved after packaging "
                            f"({tracked.describe(entry['sha256'])}); the verdicts must be "
                            "re-derived")
    try:
        generated = parse_iso(package["generated_at"])
    except (KeyError, ValueError):
        return problems + [f"{label}: generated_at is missing or not ISO-8601 UTC"]
    age_days = (moment - generated).total_seconds() / 86400.0
    if max_age_days and age_days > max_age_days:
        problems.append(f"{label}: packaged {age_days:.1f} days ago, past the {max_age_days}-day "
                        "evidence horizon")
    recorded = package.get("identity", {}).get("packaging_git_head", "")
    state = commit_state(repo_root, recorded)
    if state == "diverged":
        problems.append(f"{label}: packaged at commit {recorded[:12]}, which is not an ancestor of "
                        "this HEAD; the package belongs to a different history")
    elif state == "missing":
        problems.append(f"{label}: packaged at commit {recorded[:12] or '(unstated)'}, which this "
                        "repository does not contain")
    return problems


def input_notes(package: dict, repo_root: pathlib.Path) -> list[str]:
    """Say out loud when this tree edits evidence the package cannot speak for.

    Not a finding: the verdict is bound to the commit, so an uncommitted edit
    changes nothing here and would change CI once it lands. Staying silent would
    let someone "fix" a package by editing a manifest and never committing it.
    """
    notes: list[str] = []
    for entry in package.get("inputs", []):
        try:
            tracked = TrackedInput(repo_root, pathlib.Path(entry["path"]))
        except (ValueError, UnicodeDecodeError):
            continue
        if tracked.uncommitted():
            notes.append(f"{entry['path']} has uncommitted edits "
                         f"(worktree {tracked.worktree_sha256[:16]}… vs committed "
                         f"{tracked.committed_sha256[:16]}…); the package judges the commit")
    return notes


# ------------------------------------------------------------- self test
class SelfTest(unittest.TestCase):
    """One planted fault per failure mode; every one must make verify non-zero."""

    def setUp(self) -> None:
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="evidence-package-"))
        self.repo = self.tmp / "repo"
        self.run = self.repo / ".evidence" / "runs" / "selftest-run"
        self.run.mkdir(parents=True)
        (self.repo / REGISTRY.parent).mkdir(parents=True, exist_ok=True)
        (self.repo / CURRENT_CORPORA["nsh"]).mkdir(parents=True, exist_ok=True)
        self.frames: dict[tuple[str, str], tuple[pathlib.Path, str]] = {}
        self.write_inputs()
        self.init_git()

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    @staticmethod
    def feature(index: int) -> str:
        return f"feature-{index}"

    def write_inputs(self) -> None:
        cells, pairs = [], {}
        for index in (1, 2):
            feature = self.feature(index)
            for viewport in VIEWPORTS:
                directory = self.repo / ".evidence" / "captures" / "nsh" / f"{feature}-{viewport}"
                directory.mkdir(parents=True, exist_ok=True)
                image = directory / "image.png"
                image.write_bytes(f"pixels of {feature} {viewport}".encode())
                digest = sha256(image)
                self.frames[(feature, viewport)] = (image, digest)
                cells.append({"feature_id": feature, "surface": "nsh", "viewport": viewport,
                              "status": CELL_CERTIFIED, "reason": "",
                              "image": image.relative_to(self.repo).as_posix(), "sha256": digest,
                              "build_id": "build-1", "changed_pixels": 100, "noise_pixels": 0,
                              "required_pixels": 16, "anchor_note": ""})
            pairs[f"{feature}/nsh"] = {"feature_id": feature, "surface": "nsh",
                                        "status": CELL_CERTIFIED,
                                        "viewports": dict.fromkeys(VIEWPORTS, CELL_CERTIFIED)}
        (self.run / "certification.json").write_text(json.dumps({
            "schema_version": 1, "product_line": PRODUCT_LINE, "run_id": self.run.name,
            "generated_at": "2026-12-03T00:00:00Z",
            "features": [self.feature(1), self.feature(2)], "anchor_only_features": [],
            "surfaces": ["nsh"], "replicates": 2, "cells": cells, "pairs": pairs,
            "certified_cells": len(cells), "certified_pairs": sorted(pairs),
            "uncertified_pairs": [], "not_certifiable_surfaces": {}, "source_coherence": [],
            "capture_runs": {},
        }, indent=2) + "\n", encoding="utf-8")
        lines = ["\t".join(("feature_id", "surface", "status", "reason",
                            "standard_scenario", "compact_scenario"))]
        for index in (1, 2):
            feature = self.feature(index)
            standard = self.frames[(feature, "standard")][1]
            compact = self.frames[(feature, "compact")][1]
            reason = ("shared behaviour; " +
                      f"tracked corpus manifest rows are ok for both viewports (standard PNG "
                      f"SHA-256 {standard}; compact PNG SHA-256 {compact})")
            lines.append(f"{feature}\tnsh\tready\t{reason}\t{feature}-standard\t{feature}-compact")
        (self.repo / REGISTRY).write_text("\n".join(lines) + "\n", encoding="utf-8")
        (self.repo / EVIDENCE).write_text(
            "feature_id\tsurface\tlevel\tstatus\ttest_id\tpaths\treason\n"
            f"{self.feature(1)}\tnsh\tcontract\tanchored\tsuite\t-\t-\n"
            f"{self.feature(2)}\tnsh\tcontract\tanchored\tsuite\t-\t-\n", encoding="utf-8")
        index = ["scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth\tbytes"
                 "\tsha256\tstatus"]
        for number in (1, 2):
            for viewport in VIEWPORTS:
                path, digest = self.frames[(self.feature(number), viewport)]
                index.append(f"{self.feature(number)}-{viewport}\tpage\tdark\t1180x780\t1\t1\t1180"
                             f"\t{path.stat().st_size}\t{digest}\tok")
        (self.repo / CURRENT_CORPORA["nsh"] / INDEX_NAME).write_text(
            "\n".join(index) + "\n", encoding="utf-8")
        (self.run / "selection.json").write_text(json.dumps(
            {"features": [self.feature(1), self.feature(2)], "surfaces": ["nsh"]}), encoding="utf-8")

    def init_git(self) -> None:
        """A real history: the package's commit check must judge a real HEAD."""
        for step in (["init", "-q", "-b", "main"], ["config", "user.email", "self@test.invalid"],
                     ["config", "user.name", "Evidence Self Test"],
                     ["-c", "commit.gpgsign=false", "add", "-A"],
                     ["-c", "commit.gpgsign=false", "commit", "-q", "-m", "fixture"]):
            subprocess.run(["git", *step], cwd=self.repo, check=True,
                           capture_output=True, text=True)

    def commit_more(self) -> None:
        subprocess.run(["git", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty",
                        "-m", "later"], cwd=self.repo, check=True, capture_output=True, text=True)

    def commit_changes(self, message: str = "moved the evidence") -> None:
        """Commit a planted edit: only committed bytes are evidence."""
        subprocess.run(["git", "add", "-A"], cwd=self.repo, check=True,
                       capture_output=True, text=True)
        subprocess.run(["git", "-c", "commit.gpgsign=false", "commit", "-q", "-m", message],
                       cwd=self.repo, check=True, capture_output=True, text=True)

    def package_dir(self, name: str = "selftest-run") -> pathlib.Path:
        out = self.repo / PACKAGES_DIR / name
        build_package(self.run, out, self.repo, moment=parse_iso("2026-12-03T12:00:00Z"))
        return out

    def verify(self, package_dir: pathlib.Path, as_of: str | None = "2026-12-03T13:00:00Z") -> int:
        return verify_packages(package_dir, self.repo, MAX_AGE_DAYS, as_of)

    def mutate_json(self, package_dir: pathlib.Path, field_path: list[str], value) -> None:
        path = package_dir / PACKAGE_NAME
        document = json.loads(path.read_text(encoding="utf-8"))
        node = document
        for key in field_path[:-1]:
            node = node[key]
        node[field_path[-1]] = value
        path.write_text(json.dumps(document, indent=2, sort_keys=True), encoding="utf-8")

    def rewrite_frames(self, package_dir: pathlib.Path, mutate) -> None:
        path = package_dir / FRAMES_NAME
        rows = path.read_text(encoding="utf-8").splitlines()
        path.write_text("\n".join(mutate(rows)) + "\n", encoding="utf-8")

    def test_an_honest_package_verifies(self) -> None:
        with quiet():
            self.assertEqual(self.verify(self.package_dir()), 0)

    def test_a_directory_of_packages_verifies(self) -> None:
        self.package_dir()
        with quiet():
            self.assertEqual(verify_packages(self.repo / PACKAGES_DIR, self.repo,
                                             MAX_AGE_DAYS, "2026-12-03T13:00:00Z"), 0)

    def test_a_moved_frame_is_red(self) -> None:
        package_dir = self.package_dir()
        self.frames[(self.feature(1), "standard")][0].write_bytes(b"tampered pixels")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_missing_frame_with_no_index_row_is_red(self) -> None:
        package_dir = self.package_dir()
        path = self.frames[(self.feature(1), "standard")][0]
        path.unlink()
        index_path = self.repo / CURRENT_CORPORA["nsh"] / INDEX_NAME
        index_path.write_text("\n".join(row for row in index_path.read_text().splitlines()
                                        if not row.startswith(f"{self.feature(1)}-standard")) + "\n",
                              encoding="utf-8")
        # The receipt is only gone once the index says so *as committed*: the
        # package judges the commit, so an uncommitted deletion proves nothing.
        self.commit_changes("republish the corpus without that receipt")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_frame_the_index_denies_is_red(self) -> None:
        package_dir = self.package_dir()
        index_path = self.repo / CURRENT_CORPORA["nsh"] / INDEX_NAME
        rows = index_path.read_text(encoding="utf-8").splitlines()
        for position, row in enumerate(rows):
            if row.startswith(f"{self.feature(2)}-compact"):
                rows[position] = row.rsplit("\t", 2)[0] + "\t" + "f" * 64 + "\tok"
        index_path.write_text("\n".join(rows) + "\n", encoding="utf-8")
        self.commit_changes("republish the corpus with a different digest")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_conclusion_the_frames_deny_is_red(self) -> None:
        package_dir = self.package_dir()
        self.mutate_json(package_dir, ["conclusions", "cells_certified"], 99)
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_certified_pair_without_both_viewports_is_red(self) -> None:
        package_dir = self.package_dir()

        def drop(rows: list[str]) -> list[str]:
            for position, row in enumerate(rows):
                if row.startswith(f"{self.feature(1)}\tnsh\tcompact"):
                    rows[position] = row.replace(f"\t{CELL_CERTIFIED}\t", f"\t{CELL_UNCERTIFIED}\t", 1)
                    rows[position] = rows[position].rsplit("\t", 1)[0] + "\tmissing viewport"
            return rows

        self.rewrite_frames(package_dir, drop)
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_certified_frame_without_a_digest_is_red(self) -> None:
        package_dir = self.package_dir()

        def blank(rows: list[str]) -> list[str]:
            for position, row in enumerate(rows):
                if row.startswith(f"{self.feature(1)}\tnsh\tstandard"):
                    fields = row.split("\t")
                    fields[5] = "-"
                    rows[position] = "\t".join(fields)
            return rows

        self.rewrite_frames(package_dir, blank)
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_an_uncertified_frame_without_a_reason_is_red(self) -> None:
        package_dir = self.package_dir()

        def blanked(rows: list[str]) -> list[str]:
            for position, row in enumerate(rows):
                if row.startswith(f"{self.feature(2)}\tnsh\tcompact"):
                    fields = row.split("\t")
                    fields[3] = CELL_UNCERTIFIED
                    fields[-1] = "-"
                    rows[position] = "\t".join(fields)
            return rows

        self.rewrite_frames(package_dir, blanked)
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_moved_tracked_input_is_red(self) -> None:
        package_dir = self.package_dir()
        path = self.repo / REGISTRY
        path.write_text(path.read_text(encoding="utf-8") +
                        f"{self.feature(1)}\tnsh\timplemented\tstale row\t-\t-\n", encoding="utf-8")
        self.commit_changes()
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_an_uncommitted_edit_is_a_note_not_a_second_verdict(self) -> None:
        # The package judges the commit, so a local edit nobody committed cannot
        # flip the verdict here while CI, which only has the commit, says the
        # opposite. It is still said out loud, and it becomes a finding the
        # moment it is committed.
        package_dir = self.package_dir()
        path = self.repo / REGISTRY
        path.write_text(path.read_text(encoding="utf-8") +
                        f"{self.feature(1)}\tnsh\timplemented\tnot committed\t-\t-\n",
                        encoding="utf-8")
        with quiet():
            self.assertEqual(self.verify(package_dir), 0)
        notes = input_notes(json.loads((package_dir / PACKAGE_NAME).read_text(encoding="utf-8")),
                            self.repo)
        self.assertTrue(any(REGISTRY.as_posix() in note for note in notes), notes)
        self.commit_changes("commit the planted edit")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_registry_ready_claim_the_package_denies_is_red(self) -> None:
        package_dir = self.package_dir()

        def downgrade(rows: list[str]) -> list[str]:
            for position, row in enumerate(rows):
                if row.startswith(f"{self.feature(1)}\tnsh\tstandard"):
                    fields = row.split("\t")
                    fields[3] = CELL_UNCERTIFIED
                    fields[-1] = "the activation did not change the pixels"
                    rows[position] = "\t".join(fields)
            return rows

        self.rewrite_frames(package_dir, downgrade)
        pairs_path = package_dir / PAIRS_NAME
        pairs = pairs_path.read_text(encoding="utf-8").splitlines()
        for position, row in enumerate(pairs):
            if row.startswith(f"{self.feature(1)}\tnsh\t{CELL_CERTIFIED}"):
                pairs[position] = row.replace(CELL_CERTIFIED, CELL_UNCERTIFIED, 1)
        pairs_path.write_text("\n".join(pairs) + "\n", encoding="utf-8")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_an_expired_package_is_red(self) -> None:
        package_dir = self.package_dir()
        with quiet():
            self.assertEqual(self.verify(package_dir, as_of="2027-06-01T00:00:00Z"), 1)

    def test_a_package_from_a_foreign_commit_is_red(self) -> None:
        package_dir = self.package_dir()
        self.mutate_json(package_dir, ["identity", "packaging_git_head"], "e" * 40)
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_a_commits_forward_does_not_void_the_evidence(self) -> None:
        # Freshness binds to the evidence, not to whichever file was touched last:
        # an unrelated commit after packaging must stay green while the tracked
        # inputs still hash the same. This is the rule receipt-freshness-guard.py
        # already states, and this leg must not contradict it.
        package_dir = self.package_dir()
        self.commit_more()
        with quiet():
            self.assertEqual(self.verify(package_dir), 0)

    def test_a_package_that_disagrees_with_its_run_is_red(self) -> None:
        package_dir = self.package_dir()

        def claim(rows: list[str]) -> list[str]:
            for position, row in enumerate(rows):
                if row.startswith(f"{self.feature(1)}\tnsh\tstandard"):
                    fields = row.split("\t")
                    fields[3] = CELL_UNCERTIFIED
                    fields[-1] = "planted"
                    rows[position] = "\t".join(fields)
            return rows

        self.rewrite_frames(package_dir, claim)
        pairs_path = package_dir / PAIRS_NAME
        pairs_path.write_text("\n".join(
            row.replace(CELL_UNCERTIFIED, CELL_CERTIFIED) if row.startswith(f"{self.feature(1)}") else row
            for row in pairs_path.read_text(encoding="utf-8").splitlines()) + "\n", encoding="utf-8")
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_archives_cannot_substitute_for_current_receipts(self) -> None:
        previous = self.repo / PACKAGES_DIR / "previous"
        previous.mkdir(parents=True)
        data = {"kind": PACKAGE_KIND, "schema_version": 1,
                "captures": {"iced": {}, "bevy": {}, "slint": {}}}
        (previous / PACKAGE_NAME).write_text(json.dumps(data))
        with quiet():
            self.assertEqual(self.verify(previous.parent), SKIP_EXIT_CODE)
            self.assertEqual(verify_packages(previous.parent, self.repo, MAX_AGE_DAYS, None, True), 1)
            self.assertEqual(self.verify(previous), 1)
            data["captures"] = {"nsh": {}}
            (previous / PACKAGE_NAME).write_text(json.dumps(data))
            self.assertEqual(self.verify(previous.parent), 1)

    def test_no_packages_is_a_skip_and_never_a_green(self) -> None:
        empty = self.repo / ".evidence" / "packages"
        empty.mkdir(parents=True)
        with quiet():
            self.assertEqual(verify_packages(empty, self.repo, MAX_AGE_DAYS, None), SKIP_EXIT_CODE)

    def test_an_absent_directory_is_a_skip_and_never_a_green(self) -> None:
        with quiet():
            self.assertEqual(verify_packages(self.repo / "no-such-dir", self.repo,
                                             MAX_AGE_DAYS, None), SKIP_EXIT_CODE)

    def test_a_package_without_frames_is_red(self) -> None:
        package_dir = self.package_dir()
        (package_dir / FRAMES_NAME).unlink()
        with quiet():
            self.assertEqual(self.verify(package_dir), 1)

    def test_the_build_is_reproducible(self) -> None:
        first = self.package_dir("first")
        second = self.package_dir("second")
        self.assertEqual((first / FRAMES_NAME).read_bytes(), (second / FRAMES_NAME).read_bytes())
        self.assertEqual((first / PAIRS_NAME).read_bytes(), (second / PAIRS_NAME).read_bytes())
        one = json.loads((first / PACKAGE_NAME).read_text(encoding="utf-8"))
        two = json.loads((second / PACKAGE_NAME).read_text(encoding="utf-8"))
        # Two builds in one fixture differ only in the worktree fact they write
        # about themselves (the first package is itself a new file by the second
        # build). Everything the verdict depends on must be byte-identical.
        for document in (one, two):
            document["identity"].pop("packaging_worktree", None)
        self.assertEqual(one, two)

    def test_the_package_carries_no_image_bytes(self) -> None:
        package_dir = self.package_dir()
        body = b"".join(path.read_bytes() for path in package_dir.iterdir())
        self.assertNotIn(b"\x89PNG", body)
        self.assertLess(len(body), 64 * 1024)

    def test_an_obsolete_run_cannot_be_frozen_into_a_package(self) -> None:
        # The corpus was republished after the capture: its pixels no longer
        # match the committed index, so packaging it would only defer the red
        # from build time to verify time. Build must refuse it outright.
        index_path = self.repo / CURRENT_CORPORA["nsh"] / INDEX_NAME
        index_path.write_text("\n".join(
            row.replace(row.split("\t")[-2], "f" * 64)
            if row.startswith(f"{self.feature(1)}-standard") else row
            for row in index_path.read_text().splitlines()) + "\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(self.repo), "add", "-A"], check=True, capture_output=True)
        subprocess.run(["git", "-C", str(self.repo), "-c", "commit.gpgsign=false", "commit", "-q",
                        "--amend", "--no-edit"], check=True, capture_output=True)
        with self.assertRaisesRegex(ValueError, "committed corpus index"):
            self.package_dir()

    def test_release_mode_never_turns_absence_into_a_skip(self) -> None:
        empty = self.repo / ".evidence" / "packages"
        empty.mkdir(parents=True)
        with quiet():
            self.assertEqual(verify_packages(empty, self.repo, MAX_AGE_DAYS,
                                             None, require_coverage=True), 1)

    def test_release_mode_requires_every_ready_cell(self) -> None:
        package_dir = self.package_dir()
        pairs_path = package_dir / PAIRS_NAME
        rows = pairs_path.read_text(encoding="utf-8").splitlines()
        pairs_path.write_text("\n".join(
            row.replace(f"\t{CELL_CERTIFIED}\t", f"\t{CELL_UNCERTIFIED}\t", 1)
            if row.startswith(f"{self.feature(2)}\tnsh") else row
            for row in rows) + "\n", encoding="utf-8")
        with quiet():
            self.assertEqual(verify_packages(package_dir.parent, self.repo, MAX_AGE_DAYS,
                                             "2026-12-03T13:00:00Z",
                                             require_coverage=True), 1)


@contextlib.contextmanager
def quiet() -> "contextlib.Iterator[None]":
    """The verifier prints its verdicts; the self test only wants the exit codes."""
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer), contextlib.redirect_stderr(buffer):
        yield


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--build", action="store_true", help="package one acceptance run")
    parser.add_argument("--run", type=pathlib.Path, help="the acceptance run directory")
    parser.add_argument("--out", type=pathlib.Path, help="the package directory to write")
    parser.add_argument("--verify", type=pathlib.Path,
                        help="a package directory, or a directory of package directories")
    parser.add_argument("--repo-root", type=pathlib.Path, default=ROOT,
                        help="the repository the evidence is re-derived against")
    parser.add_argument("--max-age-days", type=int, default=MAX_AGE_DAYS,
                        help="packages older than this are expired (0 disables the check)")
    parser.add_argument("--as-of", help="override 'now' when checking expiry (ISO-8601 UTC)")
    parser.add_argument("--require-registry-coverage", action="store_true",
                        help="with --verify: every registry `ready` business/surface cell must sit in a certified package and absence is red, not skipped. For the tag-gated release path only; the daily structure gate keeps the honest skip.")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    repo_root = args.repo_root.resolve()
    if args.self_test:
        result = unittest.TextTestRunner(verbosity=2).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(SelfTest))
        return 0 if result.wasSuccessful() else 1
    try:
        if args.build:
            if not args.run:
                parser.error("--build needs --run")
            out = (args.out or repo_root / PACKAGES_DIR / args.run.resolve().name).resolve()
            package = build_package(args.run, out, repo_root)
            state = package["conclusions"]
            print(f"packaged {package['run_id']} -> {out}")
            for surface, entry in sorted(state["per_surface"].items()):
                print(f"  {surface}: {entry['pairs_certified']}/{entry['pairs']} business pairs, "
                      f"{entry['cells_certified']}/{entry['cells']} cells, "
                      f"registry ready {entry['registry_ready']}")
            return 0
        if args.verify:
            return verify_packages(args.verify, repo_root, args.max_age_days, args.as_of,
                                   args.require_registry_coverage)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"evidence package failed: {error}", file=sys.stderr)
        return 1
    parser.error("choose --build --run, --verify or --self-test")
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
