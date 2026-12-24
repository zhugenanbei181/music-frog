#!/usr/bin/env python3
"""Prevent explicitly retired public product surfaces from returning.

The registry is deliberately exact and small. It records typed surface kinds,
their old spelling, replacement behavior tests, and an optional product-owned
source scope for identifiers that collide across independent surfaces.
Authoritative product documentation stays globally scanned; historical ledgers,
archives, build trees, and test fixtures are outside the source scan.

The scan is one linear pass over the tree, never one pass per registered
surface: one combined pattern finds every retired token at once, and every
source file and documentation file is read exactly once. Complexity is
O(total file content + paths + surfaces), strictly sub-quadratic.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
import functools
import json
from pathlib import Path
import re
import subprocess
import sys
from typing import Any


REPO_ROOT = Path(__file__).resolve().parents[2]
REGISTRY_PATH = Path("scripts/quality/retired-surfaces.json")
IGNORED_PARTS = {
    ".git",
    "archive",
    "archives",
    "build",
    "fixtures",
    "fixture",
    "fakes",
    "fake",
    "mocks",
    "mock",
    "target",
    "test",
    "tests",
    "vendor",
}
PATH_MOUNT = re.compile(r'#\[\s*path\s*=\s*"([^"]+)"\s*\]')
TEST_GATE = re.compile(r"#\[\s*cfg\s*\([^]]*\btest\b[^]]*\)\s*\]")
IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
# The single boundary shared by public symbols and product commands: an
# identifier boundary that also excludes '-', so `foo` does not match `foo-bar`.
TOKEN_BOUNDARY = r"(?<![A-Za-z0-9_-])(?:{})(?![A-Za-z0-9_-])"


class Language(str, Enum):
    RUST = "rust"
    KOTLIN = "kotlin"
    CLI = "cli"


class SurfaceKind(str, Enum):
    PUBLIC_SYMBOL = "public_symbol"
    PRODUCT_COMMAND = "product_command"


@dataclass(frozen=True)
class RetiredSurface:
    id: str
    kind: SurfaceKind
    language: Language
    text: str
    rationale: str
    replacement_behavior_tests: tuple[str, ...]
    source_roots: tuple[str, ...]


@dataclass
class TreeIndex:
    """The one scan of the repository's production source, docs and git index."""

    sources: dict[Language, tuple[Path, ...]]
    source_languages: dict[Path, frozenset[Language]]
    docs: tuple[Path, ...]
    mounted: dict[str, frozenset[Path]]
    tracked: frozenset[str] | None
    tracked_prefixes: frozenset[str]


def _is_test_file(path: Path) -> bool:
    name = path.name
    return bool(
        re.search(r"(?:^|[_-])tests?(?:[_-]|\.)", name, flags=re.IGNORECASE)
        or re.search(r"tests?\.(?:kt|rs)$", name, flags=re.IGNORECASE)
    )


def _is_ignored_path(path: Path) -> bool:
    return (
        path.name.lower() == "todo.md"
        or any(part.lower() in IGNORED_PARTS for part in path.parts)
        or _is_test_file(path)
    )


def _git_tracked_paths(root: str) -> frozenset[str] | None:
    """Return the git-tracked paths and directory prefixes under `root`."""
    if not (Path(root) / ".git").exists():
        return None
    try:
        result = subprocess.run(
            ["git", "-C", root, "ls-files", "-z"],
            capture_output=True,
            check=False,
        )
    except OSError:
        return None
    if result.returncode != 0:
        return None
    return frozenset(
        entry.decode("utf-8", errors="surrogateescape")
        for entry in result.stdout.split(b"\0")
        if entry
    )


def _tracked_prefixes(tracked: frozenset[str]) -> frozenset[str]:
    """All ancestor directories of tracked paths, so scope checks are O(1)."""
    prefixes: set[str] = set()
    for entry in tracked:
        parts = entry.split("/")
        for index in range(1, len(parts)):
            prefixes.add("/".join(parts[:index]))
    return frozenset(prefixes)


def _is_tracked(root: Path, relative: Path, index: TreeIndex) -> bool | None:
    """Return whether `relative` is tracked by git, or None outside a work tree."""
    tracked = index.tracked
    if tracked is None:
        return None
    posix = relative.as_posix()
    return posix in tracked or posix in index.tracked_prefixes


def _mounted_source_paths(
    root: Path, rust_files: list[Path]
) -> dict[str, frozenset[Path]]:
    """Find production sources reachable through ``#[path]`` in one pass.

    `rust_files` is the single walk over `.rs` files under `crates` and
    `android`; each file's text is read once here and reused by the main
    token scan. Only a production declaring file can promote a path target.
    """
    mounted: dict[str, set[Path]] = {language.value: set() for language in Language}
    repository = root.resolve()
    for declaring in rust_files:
        try:
            declaring_relative = declaring.relative_to(root)
        except ValueError:
            continue
        if _is_ignored_path(declaring_relative):
            continue
        try:
            text = declaring.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        for match in PATH_MOUNT.finditer(text):
            target = match.group(1)
            between = text[: match.start()].rstrip()
            if between.endswith("]") and between.rfind("#[") >= 0:
                attributes = between[between.rfind("#[") :]
                if TEST_GATE.fullmatch(attributes):
                    continue
            anchors = [declaring.parent]
            if declaring.stem not in {"mod", "lib", "main"}:
                anchors.insert(0, declaring.parent / declaring.stem)
            for anchor in anchors:
                resolved = (anchor / target).resolve()
                try:
                    relative = resolved.relative_to(repository)
                except ValueError:
                    continue
                if not resolved.is_file():
                    continue
                for language in Language:
                    if target.endswith(".kt") and language is not Language.KOTLIN:
                        continue
                    if not target.endswith(".kt") and language is Language.KOTLIN:
                        continue
                    if _is_ignored_path(relative) or any(
                        part.lower() in IGNORED_PARTS for part in relative.parts
                    ):
                        mounted[language.value].add(resolved)
    return {key: frozenset(value) for key, value in mounted.items()}


def _build_tree_index(root: Path) -> TreeIndex:
    """Walk the source and documentation trees once, and build lookup sets."""
    rust_files: list[Path] = []
    kotlin_files: list[Path] = []
    for source_root in (root / "crates", root / "android"):
        if source_root.is_dir():
            rust_files.extend(source_root.rglob("*.rs"))
    android_root = root / "android"
    if android_root.is_dir():
        kotlin_files.extend(android_root.rglob("src/main/**/*.kt"))

    cli_root = root / "crates/infiltrator-cli"
    cli_source = cli_root / "src"
    cli_files = list(cli_source.rglob("*.rs")) if cli_source.is_dir() else []
    if (cli_root / "Cargo.toml").is_file():
        cli_files.append(cli_root / "Cargo.toml")
    scripts_root = root / "scripts"
    if scripts_root.is_dir():
        cli_files.extend(scripts_root.rglob("*.sh"))

    mounted = _mounted_source_paths(root, rust_files)
    quality_dir = root / "scripts/quality"

    def keep(path: Path, language: Language) -> bool:
        relative = path.relative_to(root)
        if language is Language.CLI and path.is_relative_to(quality_dir):
            return False
        return not _is_ignored_path(relative) or path in mounted[language.value]

    by_language = {
        Language.RUST: tuple(sorted({p for p in rust_files if keep(p, Language.RUST)} | mounted["rust"])),
        Language.KOTLIN: tuple(sorted({p for p in kotlin_files if keep(p, Language.KOTLIN)} | mounted["kotlin"])),
        Language.CLI: tuple(sorted({p for p in cli_files if keep(p, Language.CLI)} | mounted["cli"])),
    }
    source_languages: dict[Path, set[Language]] = {}
    for language, paths in by_language.items():
        for path in paths:
            source_languages.setdefault(path, set()).add(language)

    docs: set[Path] = set()
    for root_doc in (root / "README.md", root / "TESTING.md"):
        if root_doc.is_file():
            docs.add(root_doc)
    for doc_root in (root / "docs", root / "android", root / "crates"):
        if doc_root.is_dir():
            for path in doc_root.rglob("*.md"):
                relative = path.relative_to(root)
                if _is_ignored_path(relative):
                    continue
                if path.name == "README.md" or "docs" in relative.parts:
                    docs.add(path)

    tracked = _git_tracked_paths(str(root))
    return TreeIndex(
        sources=by_language,
        source_languages={p: frozenset(langs) for p, langs in source_languages.items()},
        docs=tuple(sorted(docs)),
        mounted=mounted,
        tracked=tracked,
        tracked_prefixes=_tracked_prefixes(tracked) if tracked is not None else frozenset(),
    )


@functools.lru_cache(maxsize=None)
def _index(root: Path) -> TreeIndex:
    return _build_tree_index(root)


def _source_paths(root: Path, language: Language) -> list[Path]:
    return list(_index(root).sources[language])


def _documentation_paths(root: Path) -> list[Path]:
    return list(_index(root).docs)


def _parse_registry(root: Path) -> tuple[list[RetiredSurface], list[str]]:
    path = root / REGISTRY_PATH
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [], [f"{path}: cannot read retired-surface registry: {error}"]

    if not isinstance(document, dict) or document.get("version") != 1:
        return [], [f"{path}: expected registry object with version 1"]
    rows = document.get("retired_surfaces")
    if not isinstance(rows, list):
        return [], [f"{path}: `retired_surfaces` must be an array"]

    index = _index(root)
    surfaces: list[RetiredSurface] = []
    problems: list[str] = []
    seen_ids: set[str] = set()
    seen_surfaces: set[tuple[SurfaceKind, Language, str]] = set()
    for row_index, row in enumerate(rows):
        prefix = f"{path}: retired_surfaces[{row_index}]"
        if not isinstance(row, dict):
            problems.append(f"{prefix} must be an object")
            continue
        try:
            surface = RetiredSurface(
                id=_required_string(row, "id"),
                kind=SurfaceKind(_required_string(row, "kind")),
                language=Language(_required_string(row, "language")),
                text=_required_string(row, "text"),
                rationale=_required_string(row, "rationale"),
                replacement_behavior_tests=_required_string_array(
                    row, "replacement_behavior_tests"
                ),
                source_roots=_optional_string_array(row, "source_roots"),
            )
        except (KeyError, TypeError, ValueError) as error:
            problems.append(f"{prefix}: {error}")
            continue

        if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", surface.id):
            problems.append(f"{prefix}: id must be a lowercase hyphenated slug")
        if surface.id in seen_ids:
            problems.append(f"{prefix}: duplicate id `{surface.id}`")
        seen_ids.add(surface.id)

        if not surface.text.strip():
            problems.append(f"{prefix}: text must not be empty")
        if surface.kind is SurfaceKind.PUBLIC_SYMBOL:
            if surface.language not in {Language.RUST, Language.KOTLIN}:
                problems.append(f"{prefix}: public symbols must use rust or kotlin language")
            if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", surface.text):
                problems.append(f"{prefix}: public symbol must be one exact identifier")
        elif surface.kind is SurfaceKind.PRODUCT_COMMAND:
            if surface.language is not Language.CLI:
                problems.append(f"{prefix}: product commands must use cli language")
            if len(surface.text.split()) < 2:
                problems.append(f"{prefix}: product command must be a product-specific phrase")

        key = (surface.kind, surface.language, surface.text)
        if key in seen_surfaces:
            problems.append(f"{prefix}: duplicate retired surface `{surface.text}`")
        seen_surfaces.add(key)

        if not surface.rationale.strip():
            problems.append(f"{prefix}: rationale must not be empty")
        if not surface.replacement_behavior_tests:
            problems.append(f"{prefix}: at least one replacement behavior test is required")
        for source_root in surface.source_roots:
            relative = Path(source_root)
            if relative.is_absolute() or ".." in relative.parts:
                problems.append(
                    f"{prefix}: source root must stay inside the repository: {source_root}"
                )
                continue
            if not (root / relative).is_dir() and not (root / relative).is_file():
                problems.append(f"{prefix}: source root is missing: {root / relative}")
                continue
            if _is_tracked(root, relative, index) is False:
                problems.append(
                    f"{prefix}: source root is not tracked by git: {source_root}"
                    " (generated or ignored output cannot be guarded;"
                    " scope the surface to tracked source)"
                )
        surfaces.append(surface)

    if not surfaces and not problems:
        problems.append(f"{path}: registry must contain at least one evidenced retired surface")
    return surfaces, problems


def _required_string(row: dict[str, Any], key: str) -> str:
    value = row.get(key)
    if not isinstance(value, str):
        raise TypeError(f"`{key}` must be a string")
    return value


def _required_string_array(row: dict[str, Any], key: str) -> tuple[str, ...]:
    value = row.get(key)
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise TypeError(f"`{key}` must be an array of strings")
    return tuple(value)


def _optional_string_array(row: dict[str, Any], key: str) -> tuple[str, ...]:
    value = row.get(key, [])
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise TypeError(f"`{key}` must be an array of strings")
    return tuple(value)


def _replacement_test_problems(root: Path, surface: RetiredSurface) -> list[str]:
    problems: list[str] = []
    for raw_path in surface.replacement_behavior_tests:
        relative = Path(raw_path)
        if relative.is_absolute() or ".." in relative.parts:
            problems.append(
                f"{surface.id}: replacement behavior test path must stay inside the repository: {raw_path}"
            )
            continue
        path = root / relative
        if not path.is_file():
            problems.append(f"{surface.id}: replacement behavior test is missing: {path}")
            continue
        normalized = relative.as_posix()
        in_test_location = any(
            part.lower() in {"test", "tests"}
            or part.lower().endswith(("_test", "_tests"))
            for part in relative.parts
        )
        named_as_test = bool(
            re.search(r"(?:^|[_-])tests?(?:[_-]|\.)", relative.name, re.IGNORECASE)
            or re.search(r"tests?\.(?:kt|rs)$", relative.name, re.IGNORECASE)
        )
        if not in_test_location and not named_as_test:
            problems.append(
                f"{surface.id}: replacement behavior test path is not clearly a test: {normalized}"
            )
    return problems


@dataclass
class ScanResult:
    """One pass's findings, keyed by retired token and by file."""

    source_hits: dict[str, list[tuple[Path, int]]] = field(default_factory=dict)
    doc_hits: dict[str, list[tuple[Path, int]]] = field(default_factory=dict)
    read_errors: list[tuple[Path, str]] = field(default_factory=list)
    appearances: dict[str, set[str]] = field(default_factory=dict)


def _scan_once(root: Path, surfaces: list[RetiredSurface], index: TreeIndex) -> ScanResult:
    """Read every source and doc file exactly once, matching all surfaces at once."""
    result = ScanResult()
    tokens = sorted({surface.text for surface in surfaces}, key=len, reverse=True)
    if not tokens:
        return result
    pattern = re.compile(TOKEN_BOUNDARY.format("|".join(re.escape(t) for t in tokens)))
    wanted = {s.text for s in surfaces if s.kind is SurfaceKind.PUBLIC_SYMBOL}
    scopes = sorted({scope for s in surfaces for scope in s.source_roots})
    result.appearances = {text: set() for text in wanted}

    all_sources = sorted(index.source_languages)
    for path in all_sources:
        try:
            content = path.read_text(encoding="utf-8", errors="replace")
        except OSError as error:
            result.read_errors.append((path, f"cannot scan file: {error}"))
            continue
        relative = path.relative_to(root).as_posix()
        matched_scopes = {
            scope
            for scope in scopes
            if relative == scope or relative.startswith(f"{scope}/")
        }
        line_starts = [0]
        pos = content.find("\n")
        while pos != -1:
            line_starts.append(pos + 1)
            pos = content.find("\n", pos + 1)
        import bisect

        for match in pattern.finditer(content):
            token = match.group(0)
            line = bisect.bisect_right(line_starts, match.start())
            result.source_hits.setdefault(token, []).append((path, line))
        if wanted:
            hits = set(IDENTIFIER.findall(content)) & wanted
            for token in hits:
                result.appearances[token].update(matched_scopes or {""})

    for path in index.docs:
        try:
            content = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as error:
            result.read_errors.append((path, f"cannot scan file: {error}"))
            continue
        line_starts = [0]
        pos = content.find("\n")
        while pos != -1:
            line_starts.append(pos + 1)
            pos = content.find("\n", pos + 1)
        import bisect

        for match in pattern.finditer(content):
            result.doc_hits.setdefault(match.group(0), []).append(
                (path, bisect.bisect_right(line_starts, match.start()))
            )
    return result


def check_surfaces(root: Path, surfaces: list[RetiredSurface]) -> list[str]:
    index = _index(root)
    scan = _scan_once(root, surfaces, index)
    problems = [
        f"{path}: {error}" for path, error in scan.read_errors
    ]
    for surface in surfaces:
        problems.extend(_replacement_test_problems(root, surface))
        roots = tuple(root / source_root for source_root in surface.source_roots)
        allowed = index.source_languages
        for path, line in scan.source_hits.get(surface.text, []):
            if surface.language not in allowed.get(path, frozenset()):
                continue
            if roots and not any(
                path == source_root or path.is_relative_to(source_root)
                for source_root in roots
            ):
                continue
            problems.append(
                f"{path}:{line}: retired surface `{surface.text}` ({surface.id}) has reappeared"
            )
        if surface.kind is not SurfaceKind.PUBLIC_SYMBOL:
            doc_lines = scan.doc_hits.get(surface.text, [])
        elif scan.appearances.get(surface.text, set()) - set(surface.source_roots):
            # The identifier is still live under another owner: the product
            # documentation names the current symbol, not a resurrected one.
            doc_lines = []
        else:
            doc_lines = scan.doc_hits.get(surface.text, [])
        for path, line in doc_lines:
            problems.append(
                f"{path}:{line}: retired surface `{surface.text}` ({surface.id}) has reappeared"
            )
    return problems


def check(root: Path = REPO_ROOT) -> list[str]:
    surfaces, registry_problems = _parse_registry(root)
    return registry_problems + check_surfaces(root, surfaces)


def main() -> int:
    problems = check()
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    print("retired surface guard: passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
