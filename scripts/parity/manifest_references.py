"""Read and render the corpus-manifest references kept by the parity registry.

The published corpus index is durable; its PNG bytes are local evidence and may
be absent from a checkout. A `ready` cell therefore cites the two indexed
viewport SHA-256 values, not a claim that `visual_receipts.py` re-verified the
bytes in this run.
"""
from __future__ import annotations

import csv
import re
from dataclasses import dataclass
from pathlib import Path

from corpus_layout import INDEX_NAME, SURFACE_CORPORA

CORPUS_FIELDS = ("scenario", "sha256", "status")
SHA256 = re.compile(r"[0-9a-f]{64}$")
CITATION_PREFIX = "; tracked corpus manifest rows are ok for both viewports "
CITATION_RE = re.compile(
    re.escape(CITATION_PREFIX)
    + r"\(standard PNG SHA-256 (?P<standard>[0-9a-f]{64}); "
    r"compact PNG SHA-256 (?P<compact>[0-9a-f]{64})\)$"
)


@dataclass(frozen=True)
class Citation:
    """The two exact corpus-index receipts a ready cell must carry."""

    standard: str
    compact: str

    def __post_init__(self) -> None:
        for value in (self.standard, self.compact):
            if SHA256.fullmatch(value) is None:
                raise ValueError(f"invalid corpus receipt SHA-256: {value!r}")

    def render(self) -> str:
        return (
            f"{CITATION_PREFIX}(standard PNG SHA-256 {self.standard}; "
            f"compact PNG SHA-256 {self.compact})"
        )


def parse_citation(reason: str) -> Citation | None:
    """Return the citation only when it is the reason's final, complete clause."""
    match = CITATION_RE.search(reason)
    if match is None:
        return None
    return Citation(match.group("standard"), match.group("compact"))


def corpus_index_path(root: Path, surface: str) -> Path:
    """Resolve the one corpus path through `corpus_layout`, never a local copy."""
    try:
        relative = SURFACE_CORPORA[surface]
    except KeyError as error:
        raise ValueError(f"unknown parity surface: {surface}") from error
    return root / relative / INDEX_NAME


def read_corpus_index(root: Path, surface: str) -> tuple[Path, dict[str, dict[str, str]]]:
    """Read one corpus index and reject duplicate scenario rows."""
    path = corpus_index_path(root, surface)
    if not path.is_file():
        raise ValueError(f"corpus manifest is missing: {path}")
    with path.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        fieldnames = tuple(reader.fieldnames or ())
        missing = set(CORPUS_FIELDS) - set(fieldnames)
        if missing:
            raise ValueError(f"{path}: missing corpus columns {sorted(missing)}")
        rows: dict[str, dict[str, str]] = {}
        for row in reader:
            if None in row or any(row.get(field) is None for field in CORPUS_FIELDS):
                raise ValueError(f"{path}: malformed corpus row")
            scenario = row["scenario"]
            if scenario in rows:
                raise ValueError(f"{path}: duplicate corpus scenario {scenario}")
            rows[scenario] = row
    if not rows:
        raise ValueError(f"{path}: corpus manifest is empty")
    return path, rows
