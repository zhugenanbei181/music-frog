#!/usr/bin/env python3
"""Audit every shippable dependency source against one offline review ledger.

The sources are:

* the root Cargo manifest, every workspace member's direct dependencies and
  their resolved lock;
* the standalone Bevy Android driver manifest and its lock;
* the two standalone Lumen tool manifests and their locks;
* CI Python requirements, the workflow Python pin, and workflow actions;
* host build tools installed with `cargo install`;
* the Mihomo and sing-box binary assets shipped with products;
* the AppImage and NSIS packaging tool versions;
* the Android JDK/NDK/cmdline/Build Tools/Gradle/plugin pins and the AndroidX
  version catalog.

The guard never contacts crates.io, PyPI, GitHub, or Maven. ``latest_reviewed``
is an explicitly dated manual observation stored in the ledger; the guard's job
is to keep every current declaration, every current lock/pin, and every
deliberate lag tied to that review fact. A source whose review date expires, an
entry that drifts, a missing or extra entry, and an allowlist entry that is
stale or expired are all findings.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
import tomllib
import unittest
from dataclasses import dataclass
from datetime import date
from pathlib import Path
from typing import Self

REPO_ROOT = Path(__file__).resolve().parents[2]
LEDGER = Path("scripts/quality/dependency_freshness_ledger.json")
ROOT_MANIFEST = Path("Cargo.toml")
ROOT_LOCK = Path("Cargo.lock")
DRIVER_MANIFEST = Path("android/bevy-host/driver/Cargo.toml")
DRIVER_LOCK = Path("android/bevy-host/driver/Cargo.lock")
LUMEN_TOOL_ROOT = Path("crates/infiltrator-slint/lumen-source/tools")
LUMEN_TOOLS = ("flag-renderer", "ui-preview")
DEPENDENCY_TABLES = ("dependencies", "dev-dependencies", "build-dependencies")
ANDROID_DEPENDENCY_BUILDS = (
    Path("android/app/build.gradle.kts"),
    Path("android/bevy-host/build.gradle.kts"),
    Path("android/core-host-tests/build.gradle.kts"),
)
CI_REQUIREMENTS = Path("scripts/ci-python-requirements.txt")
WORKFLOW_DIR = Path(".github/workflows")
RELEASE_WORKFLOW = WORKFLOW_DIR / "release.yml"
APPIMAGE_TOOLCHAIN = Path("packaging/linux/appimage/appimage-toolchain.json")
TOOLCHAIN_PROPERTIES = Path("android/toolchain.properties")
HOST_TOOL_PINS = {
    "cargo-apk": (Path("scripts/build-bevy-apk.sh"), "CARGO_APK_VERSION"),
    "cargo-xwin": (Path("scripts/cross-check.sh"), "CARGO_XWIN_VERSION"),
}
MIHOMO_ASSETS = Path("packaging/mihomo-assets.json")
SING_BOX_ASSETS = Path("packaging/sing-box-evidence-assets.json")
TOOLCHAIN_WRAPPER = Path("android/gradle/wrapper/gradle-wrapper.properties")
ANDROID_BUILD = Path("android/build.gradle.kts")
ANDROID_VERSION_CATALOG = Path("android/gradle/libs.versions.toml")

SOURCE_NAMES = (
    "root_cargo",
    "android_driver",
    "lumen_tools",
    "ci",
    "bin_tools",
    "engine_assets",
    "packaging_tools",
    "android_toolchain",
)
MAX_REVIEW_DAYS = 180
MIN_REASON_LENGTH = 24

ACTION_LINE = re.compile(
    r'^\s*(?:-\s*)?uses:\s*["\']?([^"\'\s#]+)', re.MULTILINE
)
PYTHON_VERSION_LINE = re.compile(
    r'^\s*python-version:\s*["\']?([^"\'\s#]+)', re.MULTILINE
)
ZIG_VERSION_LINE = re.compile(
    r'^\s+version:\s*["\']?(?P<version>\d+\.\d+\.\d+)["\']?\s*$',
    re.MULTILINE,
)
INSTALL_TOOL_PIN = re.compile(
    r"""(?P<quote>["']?)(?P<name>[a-z][a-z0-9-]*)@(?P<version>\d+\.\d+\.\d+)(?P=quote)"""
)
NSIS_VERSION_LINE = re.compile(
    r"""^\s+NSIS_VERSION:[ \t]*['"]?(\d+\.\d+(?:\.\d+)?)['"]?[ \t]*$""",
    re.MULTILINE,
)
REQUIREMENT_LINE = re.compile(
    r"^(?P<name>[A-Za-z0-9][A-Za-z0-9._-]*)"
    r"(?:\[[^\]]+\])?\s*==\s*(?P<version>[0-9][0-9A-Za-z.+!-]*)$"
)
GRADLE_DISTRIBUTION = re.compile(r"gradle-([0-9][0-9A-Za-z.+-]*)-bin\.zip")
AGP_DECLARATION = re.compile(
    r'id\("com\.android\.application"\)\s+version\s+"([^"]+)"'
)
KOTLIN_DECLARATION = re.compile(
    r'id\("org\.jetbrains\.kotlin\.(?:jvm|plugin\.compose)"\)\s+'
    r'version\s+"([^"]+)"'
)
KTLINT_DECLARATION = re.compile(
    r'id\("org\.jlleitschuh\.gradle\.ktlint"\)\s+version\s+"([^"]+)"'
)
DETEKT_DECLARATION = re.compile(
    r'id\("io\.gitlab\.arturbosch\.detekt"\)\s+version\s+"([^"]+)"'
)
ANDROID_DEPENDENCY_LITERAL = re.compile(
    r'["\']([A-Za-z0-9_.-]+:[A-Za-z0-9_.-]+:[^"\'\s]+)["\']'
)
SEMVER_TEXT = re.compile(
    r"^(?P<major>\d+)\.(?P<minor>\d+)\.(?P<patch>\d+)"
    r"(?:-(?P<pre>[0-9A-Za-z.-]+))?"
    r"(?:\+(?P<build>[0-9A-Za-z.-]+))?$"
)
REQUIREMENT_VERSION_TEXT = re.compile(
    r"^(?P<major>\d+)"
    r"(?:\.(?P<minor>\d+))?"
    r"(?:\.(?P<patch>\d+))?"
    r"(?:-(?P<pre>[0-9A-Za-z.-]+))?$"
)
REQUIREMENT_TOKEN = re.compile(
    r"(?P<op>\^|~|=|>=|<=|>|<)?\s*(?P<version>[0-9][0-9A-Za-z.+-]*)"
)


@dataclass(frozen=True)
class Version:
    major: int
    minor: int
    patch: int
    prerelease: tuple[str, ...] = ()


@dataclass(frozen=True)
class Observation:
    """One source value as it exists in the tree."""

    declared: str | None
    lock: str
    package: str | None = None


def _version_key(version: Version) -> tuple[object, ...]:
    prerelease = tuple(
        (1, int(part)) if part.isdigit() else (0, part)
        for part in version.prerelease
    )
    return (
        version.major,
        version.minor,
        version.patch,
        1 if not version.prerelease else 0,
        prerelease,
    )


def _version(text: str) -> Version | None:
    match = SEMVER_TEXT.fullmatch(text.strip())
    if match is None:
        return None
    prerelease = (
        tuple((match.group("pre") or "").split("."))
        if match.group("pre")
        else ()
    )
    return Version(
        int(match.group("major")),
        int(match.group("minor")),
        int(match.group("patch")),
        prerelease,
    )


def _version_at_least(left: Version, right: Version) -> bool:
    return _version_key(left) >= _version_key(right)


def _version_exact(left: Version, right: Version) -> bool:
    return _version_key(left) == _version_key(right)


def _requirement_version(text: str) -> tuple[Version, int] | None:
    match = REQUIREMENT_VERSION_TEXT.fullmatch(text.strip())
    if match is None:
        return None
    precision = 1 + (match.group("minor") is not None) + (
        match.group("patch") is not None
    )
    prerelease = (
        tuple((match.group("pre") or "").split("."))
        if match.group("pre")
        else ()
    )
    return (
        Version(
            int(match.group("major")),
            int(match.group("minor") or 0),
            int(match.group("patch") or 0),
            prerelease,
        ),
        precision,
    )


def _caret_upper(version: Version, precision: int) -> Version:
    if precision == 1 or version.major != 0:
        return Version(version.major + 1, 0, 0)
    if precision == 2:
        if version.minor != 0:
            return Version(0, version.minor + 1, 0)
        return Version(0, 1, 0)
    if version.minor != 0:
        return Version(0, version.minor + 1, 0)
    return Version(0, 0, version.patch + 1)


def _tilde_upper(version: Version, precision: int) -> Version:
    if precision == 1:
        return Version(version.major + 1, 0, 0)
    return Version(version.major, version.minor + 1, 0)


def _valid_requirement(requirement: str) -> bool:
    if requirement.strip() == "*":
        return True
    tokens = [token.strip() for token in requirement.split(",")]
    if not tokens or any(not token for token in tokens):
        return False
    for token in tokens:
        match = REQUIREMENT_TOKEN.fullmatch(token)
        if match is None or _requirement_version(match.group("version")) is None:
            return False
    return True


def _requirement_matches(requirement: str, version: Version) -> bool:
    """Cargo's common requirement forms, including the caret default."""

    if not _valid_requirement(requirement):
        return False
    tokens = [token.strip() for token in requirement.split(",")]
    if requirement.strip() == "*":
        return True
    for token in tokens:
        match = REQUIREMENT_TOKEN.fullmatch(token)
        assert match is not None
        parsed = _requirement_version(match.group("version"))
        assert parsed is not None
        expected, precision = parsed
        operator = match.group("op") or "^"
        match operator:
            case "^":
                matches = _version_at_least(version, expected) and _version_key(
                    version
                ) < _version_key(_caret_upper(expected, precision))
            case "~":
                matches = _version_at_least(version, expected) and _version_key(
                    version
                ) < _version_key(_tilde_upper(expected, precision))
            case "=":
                matches = _version_exact(version, expected)
            case ">=":
                matches = _version_at_least(version, expected)
            case "<=":
                matches = _version_key(version) <= _version_key(expected)
            case ">":
                matches = _version_key(version) > _version_key(expected)
            case "<":
                matches = _version_key(version) < _version_key(expected)
            case _:
                return False
        if not matches:
            return False
    return True


def _date(value: object, where: str, problems: list[str]) -> date | None:
    if not isinstance(value, str):
        problems.append(f"{where}: expected an ISO date string")
        return None
    try:
        return date.fromisoformat(value)
    except ValueError:
        problems.append(f"{where}: expected YYYY-MM-DD, got `{value}`")
        return None


def _review(
    document: dict,
    where: str,
    today: date,
    problems: list[str],
) -> None:
    reviewed_by = document.get("reviewed_by")
    if not isinstance(reviewed_by, str) or not reviewed_by.strip():
        problems.append(f"{where}: reviewed_by must name the review owner")
    reviewed_at = _date(document.get("reviewed_at"), f"{where}.reviewed_at", problems)
    review_by = _date(document.get("review_by"), f"{where}.review_by", problems)
    if reviewed_at is None or review_by is None:
        return
    if reviewed_at > today:
        problems.append(f"{where}: reviewed_at is in the future ({reviewed_at})")
    if review_by <= today:
        problems.append(
            f"{where}: review_by {review_by} has expired; re-review the source"
        )
    if review_by < reviewed_at:
        problems.append(f"{where}: review_by precedes reviewed_at")
    elif (review_by - reviewed_at).days > MAX_REVIEW_DAYS:
        problems.append(
            f"{where}: review window is {(review_by - reviewed_at).days} days,"
            f" above the {MAX_REVIEW_DAYS}-day maximum"
        )


def _mapping(value: object, where: str, problems: list[str]) -> dict:
    if not isinstance(value, dict):
        problems.append(f"{where}: expected an object")
        return {}
    return value


def _ledger_record(
    value: object,
    where: str,
    problems: list[str],
    *,
    declared_required: bool = True,
) -> dict | None:
    record = _mapping(value, where, problems)
    if not record:
        return None
    for field in ("lock", "latest_reviewed"):
        item = record.get(field)
        if not isinstance(item, str) or not item.strip():
            problems.append(f"{where}.{field}: must be a non-empty string")
    if declared_required:
        item = record.get("declared")
        if not isinstance(item, str) or not item.strip():
            problems.append(f"{where}.declared: must be a non-empty string")
    return record


def _canonical_name(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def _read_toml(path: Path, problems: list[str]) -> dict:
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        problems.append(f"{path}: cannot read: {error}")
    except tomllib.TOMLDecodeError as error:
        problems.append(f"{path}: cannot parse: {error}")
    return {}


def _lock_versions(path: Path, problems: list[str]) -> dict[str, list[str]]:
    document = _read_toml(path, problems)
    packages = document.get("package")
    if not isinstance(packages, list):
        problems.append(f"{path}: missing [[package]] entries")
        return {}
    versions: dict[str, list[str]] = {}
    for index, package in enumerate(packages):
        if not isinstance(package, dict):
            problems.append(f"{path}: package[{index}] must be an object")
            continue
        name = package.get("name")
        version = package.get("version")
        if not isinstance(name, str) or not isinstance(version, str):
            problems.append(f"{path}: package[{index}] needs string name and version")
            continue
        versions.setdefault(name, []).append(version)
    return versions


def _cargo_dependencies(
    manifest: Path,
    problems: list[str],
    *,
    workspace: bool,
) -> dict[str, Observation]:
    document = _read_toml(manifest, problems)
    tables: dict[str, object] = {}
    if workspace:
        if "patch" in document:
            problems.append(
                f"{manifest}: [patch] is not allowed; the freshness ledger"
                " must describe registry declarations, not a vendor override"
            )
        if "replace" in document:
            problems.append(f"{manifest}: [replace] is not allowed")
        workspace_table = document.get("workspace")
        tables["workspace.dependencies"] = (
            workspace_table.get("dependencies")
            if isinstance(workspace_table, dict)
            else None
        )
    else:
        tables.update({section: document[section] for section in DEPENDENCY_TABLES if section in document})
        targets = document.get("target")
        if isinstance(targets, dict):
            for target, table in targets.items():
                if isinstance(table, dict):
                    tables.update(
                        {
                            f"target.{target}.{section}": table[section]
                            for section in DEPENDENCY_TABLES
                            if section in table
                        }
                    )

    result: dict[str, Observation] = {}
    for table_name, dependencies in tables.items():
        if not isinstance(dependencies, dict):
            problems.append(f"{manifest}: missing or invalid {table_name}")
            continue
        for key, specification in dependencies.items():
            where = f"{manifest}:{table_name}.{key}"
            if isinstance(specification, str):
                declared, package = specification, key
            elif isinstance(specification, dict):
                if "path" in specification or specification.get("workspace") is True:
                    continue
                if "git" in specification or "registry" in specification:
                    problems.append(f"{where}: dependency must use crates.io")
                    continue
                declared = specification.get("version")
                package = specification.get("package", key)
                if not isinstance(package, str) or not package:
                    problems.append(f"{where}: package must be a non-empty string")
                    continue
                if not isinstance(declared, str) or not declared.strip():
                    problems.append(f"{where}: needs an explicit version")
                    continue
            else:
                problems.append(f"{where}: expected a string or table")
                continue
            observation = Observation(declared=declared, lock="", package=package)
            if key in result and result[key] != observation:
                key = f"{key}:{package}@{declared}"
            result[key] = observation
    return result


def _workspace_direct_dependencies(
    root: Path,
    problems: list[str],
) -> dict[str, Observation]:
    manifest = root / ROOT_MANIFEST
    declared = _cargo_dependencies(manifest, problems, workspace=True)
    document = _read_toml(manifest, problems)
    workspace = document.get("workspace")
    members = workspace.get("members") if isinstance(workspace, dict) else None
    if not isinstance(members, list) or not members:
        problems.append(f"{ROOT_MANIFEST}: workspace.members must be non-empty")
        return declared
    if not all(isinstance(member, str) and member for member in members):
        problems.append(f"{ROOT_MANIFEST}: workspace.members entries must be strings")
        return declared
    excluded = {
        directory
        for pattern in workspace.get("exclude", [])
        for directory in root.glob(pattern)
    }
    reviewed = set(declared.values())
    packages = {observation.package for observation in reviewed}
    for pattern in members:
        directories = sorted(set(root.glob(pattern)) - excluded)
        if not directories:
            problems.append(f"{ROOT_MANIFEST}: workspace member `{pattern}` has no manifest")
        for directory in directories:
            specs = _cargo_dependencies(directory / "Cargo.toml", problems, workspace=False)
            for observation in specs.values():
                if observation in reviewed:
                    continue
                package = observation.package
                assert package is not None
                key = f"{package}@{observation.declared}" if package in packages else package
                declared[key] = observation
                reviewed.add(observation)
                packages.add(package)
    return declared


def _resolve_rust(
    declared: dict[str, Observation],
    versions: dict[str, list[str]],
    where: str,
    problems: list[str],
) -> dict[str, Observation]:
    resolved: dict[str, Observation] = {}
    for key, observation in sorted(declared.items()):
        declared_text = observation.declared or ""
        if not declared_text.strip():
            problems.append(f"{where}.{key}: empty declaration")
            continue
        if not _valid_requirement(declared_text):
            problems.append(f"{where}.{key}: invalid requirement `{declared_text}`")
            continue
        candidate: list[tuple[Version, str]] = []
        for text in versions.get(observation.package or key, []):
            parsed = _version(text)
            if parsed is None:
                problems.append(
                    f"{where}.{key}: lock version `{text}` is not semver"
                )
                continue
            if _requirement_matches(declared_text, parsed):
                candidate.append((parsed, text))
        if not candidate:
            problems.append(
                f"{where}.{key}: declaration `{declared_text}` has no satisfying"
                f" version for package `{observation.package}` in the lock"
            )
            continue
        candidate.sort(key=lambda pair: _version_key(pair[0]))
        resolved[key] = Observation(
            declared=declared_text,
            lock=candidate[-1][1],
            package=observation.package,
        )
    return resolved


def _entry_map(
    source: dict,
    where: str,
    problems: list[str],
) -> dict[str, dict]:
    entries = _mapping(source.get("entries"), f"{where}.entries", problems)
    checked: dict[str, dict] = {}
    for key, value in entries.items():
        if not isinstance(key, str) or not key:
            problems.append(f"{where}.entries: every key must be a string")
            continue
        record = _ledger_record(value, f"{where}.entries.{key}", problems)
        if record is not None:
            checked[key] = record
    return checked


def _record_index(ledger: dict) -> dict[tuple[str, str], dict]:
    index: dict[tuple[str, str], dict] = {}
    sources = ledger.get("sources")
    if not isinstance(sources, dict):
        return index
    for source_name in SOURCE_NAMES:
        source = sources.get(source_name)
        if not isinstance(source, dict):
            continue
        for group in ("entries", "reviewed_transitive", "requirements", "actions"):
            rows = source.get(group)
            if isinstance(rows, dict):
                for key, value in rows.items():
                    if isinstance(key, str) and isinstance(value, dict):
                        index[(source_name, key)] = value
        runtime = source.get("runtime")
        if isinstance(runtime, dict):
            index[(source_name, "runtime")] = runtime
    return index


def _allowlist(
    ledger: dict,
    index: dict[tuple[str, str], dict],
    today: date,
    problems: list[str],
) -> dict[tuple[str, str], dict]:
    rows = ledger.get("allowlist", [])
    if not isinstance(rows, list):
        problems.append("allowlist: expected an array")
        return {}
    result: dict[tuple[str, str], dict] = {}
    for position, value in enumerate(rows):
        where = f"allowlist[{position}]"
        row = _mapping(value, where, problems)
        if not row:
            continue
        source = row.get("source")
        entry = row.get("entry")
        if not isinstance(source, str) or source not in SOURCE_NAMES:
            problems.append(f"{where}.source: must name one of the known sources")
            continue
        if not isinstance(entry, str) or not entry:
            problems.append(f"{where}.entry: must name the lagging ledger entry")
            continue
        key = (source, entry)
        if key in result:
            problems.append(f"{where}: duplicate allowlist entry for {source}/{entry}")
            continue
        record = index.get(key)
        if record is None:
            problems.append(f"{where}: {source}/{entry} is not in the ledger")
            continue
        current = row.get("current")
        latest = row.get("latest_reviewed")
        if not isinstance(current, str) or not current:
            problems.append(f"{where}.current: must be a non-empty string")
        if not isinstance(latest, str) or not latest:
            problems.append(f"{where}.latest_reviewed: must be a non-empty string")
        if current != record.get("lock"):
            problems.append(
                f"{where}.current: must equal {source}/{entry}.lock "
                f"(`{record.get('lock')}`)"
            )
        if latest != record.get("latest_reviewed"):
            problems.append(
                f"{where}.latest_reviewed: must equal {source}/{entry}."
                f"latest_reviewed (`{record.get('latest_reviewed')}`)"
            )
        if current == latest:
            problems.append(
                f"{where}: stale allowlist; current already equals latest_reviewed"
            )
        reason = row.get("reason")
        if not isinstance(reason, str) or len(reason.strip()) < MIN_REASON_LENGTH:
            problems.append(
                f"{where}.reason: must explain why the lag is intentional"
            )
        owner = row.get("owner")
        if not isinstance(owner, str) or not owner.strip():
            problems.append(f"{where}.owner: must name the follow-up owner")
        _review(row, where, today, problems)
        result[key] = row
    return result


def _freshness(
    source: str,
    entry: str,
    record: dict,
    observation: Observation,
    allowlist: dict[tuple[str, str], dict],
    problems: list[str],
) -> None:
    lock = record.get("lock")
    latest = record.get("latest_reviewed")
    if not isinstance(lock, str) or not isinstance(latest, str):
        return
    exception = allowlist.get((source, entry))
    if lock != latest:
        if exception is None:
            problems.append(
                f"{source}/{entry}: lock `{lock}` is behind latest_reviewed"
                f" `{latest}` without a reviewed allowlist entry"
            )
        elif exception.get("current") != observation.lock:
            problems.append(
                f"{source}/{entry}: allowlist current `{exception.get('current')}`"
                f" does not match the observed lock `{observation.lock}`"
            )
        return
    if exception is not None:
        problems.append(
            f"{source}/{entry}: stale allowlist; lock already equals"
            f" latest_reviewed `{latest}`"
        )


def _compare_entries(
    source_name: str,
    observations: dict[str, Observation],
    records: dict[str, dict],
    allowlist: dict[tuple[str, str], dict],
    problems: list[str],
    *,
    require_package: bool,
    pin_only: bool,
    allowlist_source: str | None = None,
) -> None:
    allowlist_source = allowlist_source or source_name
    current = set(observations)
    ledger = set(records)
    for key in sorted(current - ledger):
        problems.append(
            f"{source_name}/{key}: present in the tree but missing from the ledger"
        )
    for key in sorted(ledger - current):
        problems.append(
            f"{source_name}/{key}: in the ledger but no longer present in the tree"
        )
    for key in sorted(current & ledger):
        observation = observations[key]
        record = records[key]
        if require_package:
            package = record.get("package")
            if not isinstance(package, str) or not package:
                problems.append(f"{source_name}/{key}.package: must be explicit")
            elif package != observation.package:
                problems.append(
                    f"{source_name}/{key}: package `{package}` no longer matches"
                    f" the manifest package `{observation.package}`"
                )
        declared = record.get("declared")
        if not isinstance(declared, str):
            continue
        if declared != observation.declared:
            problems.append(
                f"{source_name}/{key}: declared `{observation.declared}` drifted"
                f" from ledger `{declared}`"
            )
        if pin_only and declared != record.get("lock"):
            problems.append(
                f"{source_name}/{key}: a pin-only source must spell declared"
                " and lock identically"
            )
        if record.get("lock") != observation.lock:
            problems.append(
                f"{source_name}/{key}: lock `{observation.lock}` drifted from"
                f" ledger `{record.get('lock')}`"
            )
        _freshness(
            allowlist_source, key, record, observation, allowlist, problems
        )


def _compare_transitive(
    source_name: str,
    versions: dict[str, list[str]],
    records: dict[str, dict],
    allowlist: dict[tuple[str, str], dict],
    problems: list[str],
) -> None:
    for key, record in sorted(records.items()):
        expected = record.get("lock")
        if not isinstance(expected, str):
            continue
        present = versions.get(key, [])
        if expected not in present:
            problems.append(
                f"{source_name}/{key}: reviewed transitive lock `{expected}`"
                " is absent from the lock"
            )
            continue
        parsed: list[tuple[Version, str]] = []
        for text in present:
            parsed_version = _version(text)
            if parsed_version is not None:
                parsed.append((parsed_version, text))
        if not parsed:
            problems.append(f"{source_name}/{key}: lock versions are not semver")
            continue
        parsed.sort(key=lambda pair: _version_key(pair[0]))
        observation = Observation(declared=None, lock=parsed[-1][1])
        if observation.lock != expected:
            problems.append(
                f"{source_name}/{key}: resolved lock `{observation.lock}` drifted"
                f" from reviewed transitive lock `{expected}`"
            )
        _freshness(source_name, key, record, observation, allowlist, problems)


def _parse_requirements(path: Path, problems: list[str]) -> dict[str, Observation]:
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        problems.append(f"{path}: cannot read: {error}")
        return {}
    result: dict[str, Observation] = {}
    for number, raw in enumerate(lines, start=1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        match = REQUIREMENT_LINE.fullmatch(line)
        if match is None:
            problems.append(
                f"{path}:{number}: `{line}` must be an exact `name==version` pin"
            )
            continue
        key = _canonical_name(match.group("name"))
        if key in result:
            problems.append(f"{path}:{number}: duplicate requirement `{key}`")
            continue
        result[key] = Observation(
            declared=f"=={match.group('version')}",
            lock=match.group("version"),
            package=match.group("name"),
        )
    if not result:
        problems.append(f"{path}: no exact requirement pins found")
    return result


def _install_tool_input(text: str, match: re.Match[str]) -> re.Match[str] | None:
    line_start = text.rfind("\n", 0, match.start(1)) + 1
    uses_indent = text.index("uses:", line_start, match.start(1)) - line_start
    for line in text[match.end(1) :].splitlines()[1:]:
        content = line.lstrip()
        if not content or content.startswith("#"):
            continue
        if len(line) - len(content) < uses_indent:
            break
        if content.startswith("tool:"):
            value = content.removeprefix("tool:").split("#", 1)[0].strip()
            return INSTALL_TOOL_PIN.fullmatch(value)
    return None


def _workflow_facts(
    root: Path,
    problems: list[str],
) -> tuple[dict[str, Observation], str | None, dict[str, Observation]]:
    directory = root / WORKFLOW_DIR
    paths = sorted(directory.glob("*.yml")) + sorted(directory.glob("*.yaml"))
    if not paths:
        problems.append(f"{WORKFLOW_DIR}: no workflow files found")
        return {}, None, {}
    action_refs: dict[str, set[str]] = {}
    tool_versions: dict[str, set[str]] = {}
    python_versions: set[str] = set()
    zig_versions: set[str] = set()
    requirements_consumers: list[str] = []
    for path in paths:
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as error:
            problems.append(f"{path}: cannot read: {error}")
            continue
        relative = path.relative_to(root).as_posix()
        local_actions = set()
        for match in ACTION_LINE.finditer(text):
            reference = match.group(1)
            if reference.startswith(("./", "docker://")):
                continue
            if "@" not in reference:
                problems.append(
                    f"{relative}: action `{reference}` has no immutable ref"
                )
                continue
            name, ref = reference.rsplit("@", 1)
            if not name or not ref:
                problems.append(f"{relative}: malformed action `{reference}`")
                continue
            action_refs.setdefault(name, set()).add(ref)
            local_actions.add(name)
            if name == "taiki-e/install-action":
                tool = _install_tool_input(text, match)
                if tool is None:
                    problems.append(
                        f"{relative}: taiki-e/install-action requires an exact tool@version"
                    )
                else:
                    tool_versions.setdefault(tool["name"], set()).add(tool["version"])
        if "mlugg/setup-zig" in local_actions:
            versions = ZIG_VERSION_LINE.findall(text)
            if len(versions) != 1:
                problems.append(
                    f"{relative}: mlugg/setup-zig requires one exact version input,"
                    f" found {sorted(set(versions))}"
                )
            else:
                zig_versions.add(versions[0])
        versions = PYTHON_VERSION_LINE.findall(text)
        python_versions.update(versions)
        if "actions/setup-python" in local_actions and not versions:
            problems.append(
                f"{relative}: uses actions/setup-python without an exact"
                " python-version"
            )
        if "scripts/ci-python-requirements.txt" in text:
            requirements_consumers.append(relative)
            if "actions/setup-python" not in local_actions:
                problems.append(
                    f"{relative}: consumes {CI_REQUIREMENTS} without"
                    " actions/setup-python"
                )

    actions: dict[str, Observation] = {}
    for name, refs in sorted(action_refs.items()):
        if len(refs) != 1:
            problems.append(
                f"{WORKFLOW_DIR}: action `{name}` is used at multiple refs:"
                f" {', '.join(sorted(refs))}"
            )
            continue
        ref = next(iter(refs))
        actions[name] = Observation(declared=ref, lock=ref)

    tools: dict[str, Observation] = {}
    for name, versions in sorted(tool_versions.items()):
        if len(versions) != 1:
            problems.append(
                f"{WORKFLOW_DIR}: tool `{name}` is used at multiple versions:"
                f" {', '.join(sorted(versions))}"
            )
            continue
        version = next(iter(versions))
        tools[name] = Observation(declared=version, lock=version)
    if len(zig_versions) > 1:
        problems.append(
            f"{WORKFLOW_DIR}: expected one mlugg/setup-zig version, found"
            f" {sorted(zig_versions)}"
        )
    elif len(zig_versions) == 1:
        version = next(iter(zig_versions))
        tools["zig"] = Observation(declared=version, lock=version)

    if len(python_versions) != 1:
        problems.append(
            f"{WORKFLOW_DIR}: expected one workflow python-version, found"
            f" {sorted(python_versions)}"
        )
        runtime = None
    else:
        runtime = next(iter(python_versions))
    if requirements_consumers and runtime is None:
        problems.append(
            f"{CI_REQUIREMENTS}: consumers exist but no single workflow Python pin"
        )
    return actions, runtime, tools


def _cargo_install_facts(
    root: Path,
    problems: list[str],
) -> dict[str, Observation]:
    observed: dict[str, Observation] = {}
    for name, (path, variable) in HOST_TOOL_PINS.items():
        try:
            text = (root / path).read_text(encoding="utf-8")
        except OSError as error:
            problems.append(f"{root / path}: cannot read: {error}")
            continue
        versions = re.findall(rf"^{variable}=(\d+\.\d+\.\d+)$", text, re.MULTILINE)
        if len(versions) != 1:
            problems.append(
                f"{path}: expected one active {variable}=<version> assignment for {name}"
            )
            continue
        version = versions[0]
        observed[name] = Observation(
            declared=version,
            lock=version,
            package=name,
        )
    return observed


def _engine_asset_facts(
    root: Path,
    problems: list[str],
) -> dict[str, Observation]:
    observed: dict[str, Observation] = {}
    for key, path in (("mihomo", MIHOMO_ASSETS), ("sing-box", SING_BOX_ASSETS)):
        try:
            document = json.loads((root / path).read_text(encoding="utf-8"))
        except OSError as error:
            problems.append(f"{root / path}: cannot read: {error}")
            continue
        except json.JSONDecodeError as error:
            problems.append(f"{root / path}: cannot parse: {error}")
            continue
        if key == "mihomo":
            version = document.get("version")
        else:
            release = document.get("release")
            version = release.get("version") if isinstance(release, dict) else None
        if not isinstance(version, str) or not version.strip():
            problems.append(f"{root / path}: engine release version must be a string")
            continue
        observed[key] = Observation(declared=version, lock=version)
    if not observed:
        problems.append(
            f"{MIHOMO_ASSETS} / {SING_BOX_ASSETS}: expected at least one engine"
            " release version"
        )
    return observed


def _packaging_tool_facts(
    root: Path,
    problems: list[str],
) -> dict[str, Observation]:
    observed: dict[str, Observation] = {}
    try:
        workflow = (root / RELEASE_WORKFLOW).read_text(encoding="utf-8")
    except OSError as error:
        problems.append(f"{RELEASE_WORKFLOW}: cannot read: {error}")
    else:
        versions = NSIS_VERSION_LINE.findall(workflow)
        if len(versions) != 1:
            problems.append(f"{RELEASE_WORKFLOW}: expected one exact NSIS_VERSION")
        else:
            observed["nsis"] = Observation(declared=versions[0], lock=versions[0])

    try:
        document = json.loads((root / APPIMAGE_TOOLCHAIN).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        problems.append(f"{APPIMAGE_TOOLCHAIN}: cannot load: {error}")
        return observed
    if not isinstance(document, dict):
        problems.append(f"{APPIMAGE_TOOLCHAIN}: expected an object")
        return observed
    for key, name in (("appimagetool", "appimagetool"), ("runtime", "appimage-runtime")):
        release = document.get(key)
        version = release.get("version") if isinstance(release, dict) else None
        if not isinstance(version, str) or not version or release.get("tag") != version:
            problems.append(f"{APPIMAGE_TOOLCHAIN}: {key} needs a matching release version and tag")
            continue
        observed[name] = Observation(declared=version, lock=version)
    return observed


def _properties(path: Path, problems: list[str]) -> dict[str, str]:
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        problems.append(f"{path}: cannot read: {error}")
        return {}
    result: dict[str, str] = {}
    for number, raw in enumerate(lines, start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            problems.append(f"{path}:{number}: expected key=value")
            continue
        key, value = line.split("=", 1)
        key = key.strip()
        value = value.strip()
        if not key or not value:
            problems.append(f"{path}:{number}: empty key or value")
            continue
        if key in result:
            problems.append(f"{path}:{number}: duplicate key `{key}`")
            continue
        result[key] = value
    return result


def _toolchain_facts(root: Path, problems: list[str]) -> dict[str, Observation]:
    properties = _properties(root / TOOLCHAIN_PROPERTIES, problems)
    required = (
        "java.major",
        "java.bootstrap.version",
        "java.bootstrap.directory",
        "android.ndk.version",
        "android.cmdline.tools.version",
        "android.cmdline.tools.revision",
        "android.sdk.platform",
        "android.build.tools",
        "android.platform.tools.revision",
        "android.emulator.api",
        "android.emulator.image",
        "android.emulator.revision",
        "android.emulator.image.revision",
    )
    for key in required:
        if not properties.get(key):
            problems.append(f"{TOOLCHAIN_PROPERTIES}: missing `{key}`")
    java_major = properties.get("java.major")
    jdk = properties.get("java.bootstrap.version")
    if java_major and jdk:
        leading = jdk.split(".", 1)[0]
        if leading != java_major:
            problems.append(
                f"{TOOLCHAIN_PROPERTIES}: java.major `{java_major}`"
                f" disagrees with bootstrap version `{jdk}`"
            )
    directory = properties.get("java.bootstrap.directory")
    if jdk and directory and directory != f"jdk-{jdk}":
        problems.append(
            f"{TOOLCHAIN_PROPERTIES}: java.bootstrap.directory"
            f" `{directory}` must be `jdk-{jdk}`"
        )

    wrapper = _properties(root / TOOLCHAIN_WRAPPER, problems)
    distribution = wrapper.get("distributionUrl", "")
    gradle_match = GRADLE_DISTRIBUTION.search(distribution)
    if gradle_match is None:
        problems.append(
            f"{TOOLCHAIN_WRAPPER}: distributionUrl must name a"
            " `gradle-<version>-bin.zip` archive"
        )
        gradle = None
    else:
        gradle = gradle_match.group(1)

    try:
        build_text = (root / ANDROID_BUILD).read_text(encoding="utf-8")
    except OSError as error:
        problems.append(f"{ANDROID_BUILD}: cannot read: {error}")
        build_text = ""
    agp_matches = set(AGP_DECLARATION.findall(build_text))
    if len(agp_matches) != 1:
        problems.append(
            f"{ANDROID_BUILD}: expected one com.android.application version,"
            f" found {sorted(agp_matches)}"
        )
        agp = None
    else:
        agp = next(iter(agp_matches))
    kotlin_matches = set(KOTLIN_DECLARATION.findall(build_text))
    if len(kotlin_matches) != 1:
        problems.append(
            f"{ANDROID_BUILD}: expected one Kotlin plugin version,"
            f" found {sorted(kotlin_matches)}"
        )
        kotlin = None
    else:
        kotlin = next(iter(kotlin_matches))
    ktlint_matches = set(KTLINT_DECLARATION.findall(build_text))
    if len(ktlint_matches) != 1:
        problems.append(
            f"{ANDROID_BUILD}: expected one ktlint plugin version,"
            f" found {sorted(ktlint_matches)}"
        )
        ktlint = None
    else:
        ktlint = next(iter(ktlint_matches))
    detekt_matches = set(DETEKT_DECLARATION.findall(build_text))
    if len(detekt_matches) != 1:
        problems.append(
            f"{ANDROID_BUILD}: expected one Detekt plugin version,"
            f" found {sorted(detekt_matches)}"
        )
        detekt = None
    else:
        detekt = next(iter(detekt_matches))

    values = {
        "jdk": jdk,
        "ndk": properties.get("android.ndk.version"),
        "cmdline_tools": properties.get("android.cmdline.tools.version"),
        "cmdline_tools_revision": properties.get(
            "android.cmdline.tools.revision"
        ),
        "sdk_platform": properties.get("android.sdk.platform"),
        "build_tools": properties.get("android.build.tools"),
        "platform_tools": properties.get("android.platform.tools.revision"),
        "emulator": properties.get("android.emulator.revision"),
        "emulator_image": properties.get("android.emulator.image.revision"),
        "gradle": gradle,
        "agp": agp,
        "kotlin": kotlin,
        "ktlint": ktlint,
        "detekt": detekt,
    }
    return {
        key: Observation(declared=value, lock=value)
        for key, value in values.items()
        if isinstance(value, str) and value
    }


def _android_catalog_facts(root: Path, problems: list[str]) -> dict[str, Observation]:
    """Every AndroidX/Maven version and every Gradle dependency declaration."""

    document = _read_toml(root / ANDROID_VERSION_CATALOG, problems)
    versions = document.get("versions")
    if not isinstance(versions, dict) or not versions:
        problems.append(f"{ANDROID_VERSION_CATALOG}: [versions] must be non-empty")
        return {}

    facts: dict[str, Observation] = {}
    for key, value in versions.items():
        if not isinstance(key, str) or not key:
            problems.append(f"{ANDROID_VERSION_CATALOG}: version keys must be strings")
            continue
        if not isinstance(value, str) or not value.strip():
            problems.append(
                f"{ANDROID_VERSION_CATALOG}: version `{key}` must be a string"
            )
            continue
        facts[key] = Observation(declared=value, lock=value)

    libraries = document.get("libraries")
    if not isinstance(libraries, dict):
        problems.append(f"{ANDROID_VERSION_CATALOG}: [libraries] must be an object")
    else:
        # A Compose BOM owns the versions of the libraries it manages. Those
        # declarations carry no version on purpose: adding one would override
        # the BOM and silently split the Compose set. Only a library the BOM
        # does not manage has to name a version.ref, so the guard has to tell
        # the two apart instead of demanding a ref from every entry.
        bom_modules = {
            specification["module"]
            for specification in libraries.values()
            if isinstance(specification, dict)
            and specification.get("module") == "androidx.compose:compose-bom"
        }
        bom_managed_prefixes = (
            "androidx.compose.",
            "androidx.compose.material3:",
        ) if bom_modules else ()
        for name, specification in libraries.items():
            version = specification.get("version") if isinstance(specification, dict) else None
            reference = version.get("ref") if isinstance(version, dict) else None
            module = specification.get("module") if isinstance(specification, dict) else None
            if reference is None and isinstance(module, str) and module.startswith(bom_managed_prefixes):
                continue
            if not isinstance(reference, str) or reference not in versions:
                problems.append(
                    f"{ANDROID_VERSION_CATALOG}: library `{name}` must use"
                    " a version.ref present in [versions]"
                )

    for build in ANDROID_DEPENDENCY_BUILDS:
        try:
            text = (root / build).read_text(encoding="utf-8")
        except OSError as error:
            problems.append(f"{build}: cannot read: {error}")
            continue
        for coordinate in ANDROID_DEPENDENCY_LITERAL.findall(text):
            problems.append(
                f"{build}: dependency `{coordinate}` pins a"
                " version outside libs.versions.toml"
            )
    return facts


def _lumen_tool_observations(
    root: Path,
    problems: list[str],
) -> dict[str, Observation]:
    observations: dict[str, Observation] = {}
    for tool in LUMEN_TOOLS:
        directory = root / LUMEN_TOOL_ROOT / tool
        declared = _cargo_dependencies(directory / "Cargo.toml", problems, workspace=False)
        if not declared:
            problems.append(f"{directory}: no tool dependencies found")
        lock = _lock_versions(directory / "Cargo.lock", problems)
        resolved = _resolve_rust(declared, lock, f"lumen_tools/{tool}", problems)
        observations.update({f"{tool}/{key}": value for key, value in resolved.items()})
    return observations


def _reviewed_transitive(
    source_name: str,
    source: dict,
    versions: dict[str, list[str]],
    allowlist: dict[tuple[str, str], dict],
    problems: list[str],
) -> None:
    where = f"ledger.sources.{source_name}.reviewed_transitive"
    rows = _mapping(source.get("reviewed_transitive", {}), where, problems)
    records = {}
    for key, value in rows.items():
        record = _ledger_record(value, f"{where}.{key}", problems, declared_required=False)
        if record is not None:
            records[key] = record
    _compare_transitive(source_name, versions, records, allowlist, problems)


def _validate_ledger_shape(
    ledger: dict,
    today: date,
    problems: list[str],
) -> dict[str, dict]:
    if ledger.get("schema") != 1:
        problems.append("ledger.schema: must be 1")
    policy = _mapping(ledger.get("review_policy"), "ledger.review_policy", problems)
    if policy.get("offline") is not True:
        problems.append("ledger.review_policy.offline: must be true")
    if policy.get("max_review_days") != MAX_REVIEW_DAYS:
        problems.append(
            f"ledger.review_policy.max_review_days: must be {MAX_REVIEW_DAYS}"
        )
    latest_source = policy.get("latest_source")
    if not isinstance(latest_source, str) or len(latest_source.strip()) < 20:
        problems.append(
            "ledger.review_policy.latest_source: must explain the manual"
            " upstream review snapshot"
        )

    sources = _mapping(ledger.get("sources"), "ledger.sources", problems)
    for name in sorted(set(sources) - set(SOURCE_NAMES)):
        problems.append(f"ledger.sources.{name}: unknown source")
    checked: dict[str, dict] = {}
    for name in SOURCE_NAMES:
        source = _mapping(sources.get(name), f"ledger.sources.{name}", problems)
        if not source:
            continue
        _review(source, f"ledger.sources.{name}", today, problems)
        checked[name] = source
    return checked


def check_tree(
    root: Path = REPO_ROOT,
    *,
    ledger_path: Path | None = None,
    today: date | None = None,
) -> list[str]:
    root = root.resolve()
    today = today or date.today()
    ledger_file = ledger_path or (root / LEDGER)
    problems: list[str] = []
    try:
        ledger = json.loads(ledger_file.read_text(encoding="utf-8"))
    except OSError as error:
        return [f"{ledger_file}: cannot read the freshness ledger: {error}"]
    except json.JSONDecodeError as error:
        return [f"{ledger_file}: cannot parse the freshness ledger: {error}"]
    if not isinstance(ledger, dict):
        return [f"{ledger_file}: ledger root must be an object"]

    sources = _validate_ledger_shape(ledger, today, problems)
    index = _record_index(ledger)
    allowlist = _allowlist(ledger, index, today, problems)

    root_source = sources.get("root_cargo", {})
    root_manifest = _workspace_direct_dependencies(root, problems)
    root_lock = _lock_versions(root / ROOT_LOCK, problems)
    root_observed = _resolve_rust(
        root_manifest, root_lock, "root_cargo", problems
    )
    root_records = _entry_map(
        root_source, "ledger.sources.root_cargo", problems
    )
    _compare_entries(
        "root_cargo",
        root_observed,
        root_records,
        allowlist,
        problems,
        require_package=True,
        pin_only=False,
    )
    _reviewed_transitive("root_cargo", root_source, root_lock, allowlist, problems)

    driver_source = sources.get("android_driver", {})
    driver_manifest = _cargo_dependencies(
        root / DRIVER_MANIFEST, problems, workspace=False
    )
    driver_lock = _lock_versions(root / DRIVER_LOCK, problems)
    driver_observed = _resolve_rust(
        driver_manifest, driver_lock, "android_driver", problems
    )
    driver_records = _entry_map(
        driver_source, "ledger.sources.android_driver", problems
    )
    _compare_entries(
        "android_driver",
        driver_observed,
        driver_records,
        allowlist,
        problems,
        require_package=True,
        pin_only=False,
    )
    _reviewed_transitive("android_driver", driver_source, driver_lock, allowlist, problems)

    lumen_source = sources.get("lumen_tools", {})
    lumen_observed = _lumen_tool_observations(root, problems)
    lumen_records = _entry_map(
        lumen_source, "ledger.sources.lumen_tools", problems
    )
    _compare_entries(
        "lumen_tools",
        lumen_observed,
        lumen_records,
        allowlist,
        problems,
        require_package=True,
        pin_only=False,
    )

    ci_source = sources.get("ci", {})
    requirements = _parse_requirements(root / CI_REQUIREMENTS, problems)
    actions, runtime, tools = _workflow_facts(root, problems)
    requirement_records = _entry_map(
        {"entries": ci_source.get("requirements")},
        "ledger.sources.ci.requirements",
        problems,
    )
    _compare_entries(
        "ci/requirements",
        requirements,
        requirement_records,
        allowlist,
        problems,
        require_package=False,
        pin_only=False,
        allowlist_source="ci",
    )
    action_records = _entry_map(
        {"entries": ci_source.get("actions")},
        "ledger.sources.ci.actions",
        problems,
    )
    _compare_entries(
        "ci/actions",
        actions,
        action_records,
        allowlist,
        problems,
        require_package=False,
        pin_only=True,
        allowlist_source="ci",
    )
    _compare_entries(
        "ci/tools",
        tools,
        _entry_map({"entries": ci_source.get("tools")}, "ledger.sources.ci.tools", problems),
        allowlist,
        problems,
        require_package=False,
        pin_only=True,
        allowlist_source="ci",
    )
    runtime_record = _ledger_record(
        ci_source.get("runtime"),
        "ledger.sources.ci.runtime",
        problems,
    )
    if runtime_record is not None:
        if runtime is None:
            problems.append(
                "ci/runtime: no single workflow python-version can be compared"
            )
        else:
            observation = Observation(declared=runtime, lock=runtime)
            if runtime_record.get("declared") != runtime:
                problems.append(
                    f"ci/runtime: workflow python-version `{runtime}` drifted"
                    f" from ledger `{runtime_record.get('declared')}`"
                )
            if runtime_record.get("lock") != runtime:
                problems.append(
                    f"ci/runtime: lock `{runtime}` drifted from ledger"
                    f" `{runtime_record.get('lock')}`"
                )
            _freshness(
                "ci",
                "runtime",
                runtime_record,
                observation,
                allowlist,
                problems,
            )

    bin_tools_source = sources.get("bin_tools", {})
    binary_tools = _cargo_install_facts(root, problems)
    binary_records = _entry_map(
        bin_tools_source, "ledger.sources.bin_tools", problems
    )
    _compare_entries(
        "bin_tools",
        binary_tools,
        binary_records,
        allowlist,
        problems,
        require_package=True,
        pin_only=True,
    )

    engine_source = sources.get("engine_assets", {})
    engine_assets = _engine_asset_facts(root, problems)
    engine_records = _entry_map(
        engine_source, "ledger.sources.engine_assets", problems
    )
    _compare_entries(
        "engine_assets",
        engine_assets,
        engine_records,
        allowlist,
        problems,
        require_package=False,
        pin_only=True,
    )

    packaging = _packaging_tool_facts(root, problems)
    packaging_records = _entry_map(
        sources.get("packaging_tools", {}), "ledger.sources.packaging_tools", problems
    )
    _compare_entries(
        "packaging_tools",
        packaging,
        packaging_records,
        allowlist,
        problems,
        require_package=False,
        pin_only=True,
    )

    toolchain_source = sources.get("android_toolchain", {})
    toolchain = {
        **_toolchain_facts(root, problems),
        **_android_catalog_facts(root, problems),
    }
    toolchain_records = _entry_map(
        toolchain_source, "ledger.sources.android_toolchain", problems
    )
    _compare_entries(
        "android_toolchain",
        toolchain,
        toolchain_records,
        allowlist,
        problems,
        require_package=False,
        pin_only=True,
    )

    return problems


def _summary(root: Path = REPO_ROOT) -> dict[str, int]:
    try:
        ledger = json.loads((root / LEDGER).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"sources": 0, "entries": 0, "allowlist": 0}
    sources = ledger.get("sources") if isinstance(ledger, dict) else None
    sources = sources if isinstance(sources, dict) else {}
    entries = 0
    for source in sources.values():
        if not isinstance(source, dict):
            continue
        for group in (
            "entries",
            "reviewed_transitive",
            "requirements",
            "actions",
            "tools",
        ):
            rows = source.get(group)
            if isinstance(rows, dict):
                entries += len(rows)
        if isinstance(source.get("runtime"), dict):
            entries += 1
    allowlist = ledger.get("allowlist", []) if isinstance(ledger, dict) else []
    return {
        "sources": len(sources),
        "entries": entries,
        "allowlist": len(allowlist) if isinstance(allowlist, list) else 0,
    }


def _report(root: Path, problems: list[str], today: date) -> dict[str, object]:
    return {
        "schema": 1,
        "offline": True,
        "date": today.isoformat(),
        "status": "clean" if not problems else "findings",
        "findings": problems,
        "summary": {
            **_summary(root),
            "finding_count": len(problems),
        },
    }


class DependencyFreshnessSelfTest(unittest.TestCase):
    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(check_tree(REPO_ROOT), [])

    def test_scratch_fixture_is_clean(self) -> None:
        with _fixture() as fixture:
            self.assertEqual(fixture.check(), [])

    def test_root_declaration_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_manifest('demo = "1.2.3"\n')
            problems = fixture.check()
        self.assertTrue(
            any("declared `1.2.3` drifted" in item for item in problems)
        )

    def test_root_lock_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_lock("1.2.4")
            problems = fixture.check()
        self.assertTrue(any("lock `1.2.4` drifted" in item for item in problems))

    def test_missing_and_extra_ledger_entries_are_reported(self) -> None:
        with _fixture() as fixture:
            ledger = fixture.ledger()
            ledger["sources"]["root_cargo"]["entries"]["ghost"] = {
                "package": "ghost",
                "declared": "1",
                "lock": "1.0.0",
                "latest_reviewed": "1.0.0",
            }
            del ledger["sources"]["root_cargo"]["entries"]["demo"]
            fixture.write_ledger(ledger)
            problems = fixture.check()
        self.assertTrue(any("missing from the ledger" in item for item in problems))
        self.assertTrue(any("no longer present in the tree" in item for item in problems))

    def test_invalid_declaration_and_unsatisfied_lock_are_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_manifest('demo = "wat"\n')
            problems = fixture.check()
        self.assertTrue(any("invalid requirement `wat`" in item for item in problems))

        with _fixture() as fixture:
            fixture.write_manifest('demo = "2"\n')
            problems = fixture.check()
        self.assertTrue(any("no satisfying version" in item for item in problems))

    def test_expired_source_review_is_reported(self) -> None:
        with _fixture() as fixture:
            ledger = fixture.ledger()
            ledger["sources"]["root_cargo"]["review_by"] = "2026-12-01"
            fixture.write_ledger(ledger)
            problems = fixture.check()
        self.assertTrue(any("review_by 2026-12-01 has expired" in item for item in problems))

    def test_expired_allowlist_and_stale_allowlist_are_reported(self) -> None:
        with _fixture() as fixture:
            ledger = fixture.ledger()
            ledger["sources"]["android_toolchain"]["entries"]["gradle"][
                "latest_reviewed"
            ] = "9.9.3"
            ledger["allowlist"] = [
                {
                    "source": "android_toolchain",
                    "entry": "gradle",
                    "current": "9.7.1",
                    "latest_reviewed": "9.9.3",
                    "reason": "Blocked by the upstream support matrix for this release line.",
                    "owner": "REL-0745",
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-01-01",
                    "review_by": "2026-02-01",
                }
            ]
            fixture.write_ledger(ledger)
            problems = fixture.check()
        self.assertTrue(any("has expired" in item for item in problems))

        with _fixture() as fixture:
            ledger = fixture.ledger()
            ledger["allowlist"] = [
                {
                    "source": "root_cargo",
                    "entry": "demo",
                    "current": "1.2.3",
                    "latest_reviewed": "1.2.3",
                    "reason": "This allowlist entry is deliberately stale for the test.",
                    "owner": "REL-0745",
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                }
            ]
            fixture.write_ledger(ledger)
            problems = fixture.check()
        self.assertTrue(any("stale allowlist" in item for item in problems))

    def test_valid_allowlist_covers_a_reviewed_lag(self) -> None:
        with _fixture() as fixture:
            ledger = fixture.ledger()
            ledger["sources"]["root_cargo"]["entries"]["demo"]["latest_reviewed"] = "1.3.0"
            ledger["allowlist"] = [
                {
                    "source": "root_cargo",
                    "entry": "demo",
                    "current": "1.2.3",
                    "latest_reviewed": "1.3.0",
                    "reason": "Upstream 1.3 is blocked by another owner in this self-test.",
                    "owner": "REL-0745",
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                }
            ]
            fixture.write_ledger(ledger)
            problems = fixture.check()
        self.assertFalse(any("without a reviewed allowlist" in item for item in problems))

    def test_android_driver_transitive_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_driver_lock("9.9.9")
            problems = fixture.check()
        self.assertTrue(any("reviewed transitive lock" in item for item in problems))

    def test_unpinned_python_requirement_and_workflow_action_drift_are_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_requirements("demo\n")
            text = fixture.workflow_text().replace("actions/checkout@v7", "actions/checkout@v8")
            fixture.write_workflow(text)
            problems = fixture.check()
        self.assertTrue(any("must be an exact `name==version` pin" in item for item in problems))
        self.assertTrue(any("ci/actions/actions/checkout" in item for item in problems))

    def test_workflow_python_and_requirement_drift_are_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_requirements("demo==1.2.4\n")
            fixture.write_workflow(
                fixture.workflow_text().replace("3.15.2", "3.15.1")
            )
            problems = fixture.check()
        self.assertTrue(any("ci/runtime" in item for item in problems))
        self.assertTrue(any("ci/requirements/demo" in item for item in problems))

    def test_installed_tool_must_match_its_exact_reviewed_version(self) -> None:
        with _fixture() as fixture:
            workflow = fixture.workflow_text()
            fixture.write_workflow(workflow.replace("cargo-demo@1.2.3", "cargo-demo@latest"))
            self.assertTrue(any("exact tool@version" in item for item in fixture.check()))
            fixture.write_workflow(workflow.replace("cargo-demo@1.2.3", "cargo-demo@1.2.4"))
            self.assertTrue(any("ci/tools/cargo-demo" in item for item in fixture.check()))

    def test_host_build_tool_pin_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            (fixture.root / "scripts/build-bevy-apk.sh").write_text(
                "CARGO_APK_VERSION=0.11.0\n",
                encoding="utf-8",
            )
            problems = fixture.check()
        self.assertTrue(
            any(
                "bin_tools/cargo-apk: declared `0.11.0` drifted" in item
                for item in problems
            )
        )

    def test_engine_asset_version_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            (fixture.root / "packaging/mihomo-assets.json").write_text(
                json.dumps({"version": "v1.19.35"}) + "\n",
                encoding="utf-8",
            )
            problems = fixture.check()
        self.assertTrue(
            any("engine_assets/mihomo" in item for item in problems)
        )

    def test_packaging_tool_version_drift_is_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_packaging_tools(nsis="3.12", runtime="continuous")
            problems = fixture.check()
        self.assertTrue(any("packaging_tools/nsis" in item for item in problems))
        self.assertTrue(any("packaging_tools/appimage-runtime" in item for item in problems))

    def test_toolchain_gradle_and_agp_drift_are_reported(self) -> None:
        with _fixture() as fixture:
            fixture.write_wrapper("9.8.0")
            fixture.write_build("9.4.0")
            problems = fixture.check()
        self.assertTrue(any("android_toolchain/gradle" in item for item in problems))
        self.assertTrue(any("android_toolchain/agp" in item for item in problems))

    def test_missing_source_file_is_reported(self) -> None:
        with _fixture() as fixture:
            (fixture.root / "scripts/ci-python-requirements.txt").unlink()
            problems = fixture.check()
        self.assertTrue(any("cannot read" in item for item in problems))

    def test_a_bom_managed_compose_library_needs_no_version_ref(self) -> None:
        # Compose BOM owns these versions; naming one would override the BOM.
        with _fixture() as fixture:
            (fixture.root / "android/gradle/libs.versions.toml").write_text(
                "[versions]\n"
                'compose-bom = "2026.11.01"\n\n'
                "[libraries]\n"
                "compose-bom = { module = \"androidx.compose:compose-bom\","
                " version.ref = \"compose-bom\" }\n"
                "material3 = { module = \"androidx.compose.material3:material3\" }\n",
                encoding="utf-8",
            )
            self.assertEqual(fixture.check(), [])

    def test_a_library_the_bom_does_not_manage_still_needs_a_version_ref(self) -> None:
        with _fixture() as fixture:
            (fixture.root / "android/gradle/libs.versions.toml").write_text(
                "[versions]\n"
                'compose-bom = "2026.11.01"\n\n'
                "[libraries]\n"
                "compose-bom = { module = \"androidx.compose:compose-bom\","
                " version.ref = \"compose-bom\" }\n"
                "activity = { module = \"androidx.activity:activity-compose\" }\n",
                encoding="utf-8",
            )
            problems = fixture.check()
        self.assertTrue(any("library `activity` must use a version.ref" in item for item in problems))


class _Fixture:
    def __init__(self) -> None:
        self._temporary = tempfile.TemporaryDirectory()
        self.root = Path(self._temporary.name)
        (self.root / "scripts/quality").mkdir(parents=True)
        (self.root / ".github/workflows").mkdir(parents=True)
        (self.root / "android/bevy-host/driver").mkdir(parents=True)
        (self.root / "android/app").mkdir(parents=True)
        (self.root / "android/bevy-host").mkdir(parents=True, exist_ok=True)
        (self.root / "android/core-host-tests").mkdir(parents=True, exist_ok=True)
        (self.root / "android/gradle").mkdir(parents=True)
        (self.root / "android/gradle/wrapper").mkdir(parents=True)
        (self.root / "member").mkdir(parents=True)
        (self.root / "crates/infiltrator-slint/lumen-source/tools/flag-renderer").mkdir(
            parents=True
        )
        (self.root / "crates/infiltrator-slint/lumen-source/tools/ui-preview").mkdir(
            parents=True
        )
        self.write_manifest('demo = "1.2"\n')
        self.write_lock("1.2.3")
        self.write_member_manifest()
        self.write_driver_manifest()
        self.write_driver_lock("1.8.9")
        self.write_lumen_tools()
        self.write_requirements("demo==1.2.3\n")
        self.write_workflow(self.workflow_text())
        self.write_bevy_apk_build()
        self.write_cross_check()
        self.write_engine_assets()
        self.write_packaging_tools()
        self.write_properties()
        self.write_wrapper("9.7.1")
        self.write_build("9.3.3")
        self.write_app_build()
        self.write_sibling_builds()
        self.write_version_catalog()
        self.write_ledger(self.default_ledger())

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_excuses) -> None:
        self._temporary.cleanup()

    def write_manifest(self, dependencies: str) -> None:
        (self.root / "Cargo.toml").write_text(
            "[workspace]\nmembers = [\"member\"]\n\n"
            "[workspace.dependencies]\n"
            + dependencies,
            encoding="utf-8",
        )

    def write_lock(self, version: str) -> None:
        (self.root / "Cargo.lock").write_text(
            "version = 4\n\n"
            f'[[package]]\nname = "demo"\nversion = "{version}"\n\n'
            '[[package]]\nname = "demo_member"\nversion = "1.0.0"\n',
            encoding="utf-8",
        )

    def write_member_manifest(self) -> None:
        (self.root / "member/Cargo.toml").write_text(
            '[package]\nname = "member"\nversion = "0.1.0"\n\n'
            "[dependencies]\ndemo_member = \"1\"\n",
            encoding="utf-8",
        )

    def write_driver_manifest(self) -> None:
        (self.root / "android/bevy-host/driver/Cargo.toml").write_text(
            "[package]\nname = \"driver\"\nversion = \"0.1.0\"\n\n"
            "[dependencies]\ndemo = \"1\"\n",
            encoding="utf-8",
        )

    def write_driver_lock(self, transitive: str) -> None:
        (self.root / "android/bevy-host/driver/Cargo.lock").write_text(
            "version = 4\n\n"
            "[[package]]\nname = \"demo\"\nversion = \"1.2.3\"\n\n"
            f"[[package]]\nname = \"blake3\"\nversion = \"{transitive}\"\n",
            encoding="utf-8",
        )

    def write_lumen_tools(self) -> None:
        for tool in ("flag-renderer", "ui-preview"):
            directory = (
                self.root
                / "crates/infiltrator-slint/lumen-source/tools"
                / tool
            )
            (directory / "Cargo.toml").write_text(
                '[package]\nname = "tool"\nversion = "0.1.0"\n\n'
                "[dependencies]\ndemo = \"1\"\n",
                encoding="utf-8",
            )
            (directory / "Cargo.lock").write_text(
                "version = 4\n\n"
                '[[package]]\nname = "demo"\nversion = "1.2.3"\n',
                encoding="utf-8",
            )

    def write_requirements(self, text: str) -> None:
        (self.root / "scripts/ci-python-requirements.txt").write_text(
            text, encoding="utf-8"
        )

    def write_bevy_apk_build(self) -> None:
        (self.root / "scripts/build-bevy-apk.sh").write_text(
            "CARGO_APK_VERSION=0.10.0\n",
            encoding="utf-8",
        )

    def write_cross_check(self) -> None:
        (self.root / "scripts/cross-check.sh").write_text(
            "#!/usr/bin/env bash\n"
            "CARGO_XWIN_VERSION=0.24.2\n",
            encoding="utf-8",
        )

    def write_engine_assets(self) -> None:
        (self.root / "packaging").mkdir(parents=True)
        (self.root / "packaging/mihomo-assets.json").write_text(
            json.dumps({"version": "v1.19.34"}) + "\n", encoding="utf-8"
        )
        (self.root / "packaging/sing-box-evidence-assets.json").write_text(
            json.dumps({"release": {"version": "v1.14.7"}}) + "\n",
            encoding="utf-8",
        )

    def write_packaging_tools(self, nsis: str = "3.13", runtime: str = "20251108") -> None:
        (self.root / RELEASE_WORKFLOW).write_text(f"env:\n  NSIS_VERSION: '{nsis}'\n", encoding="utf-8")
        appimage = self.root / APPIMAGE_TOOLCHAIN
        appimage.parent.mkdir(parents=True, exist_ok=True)
        appimage.write_text(
            json.dumps({
                "appimagetool": {"version": "1.9.1", "tag": "1.9.1"},
                "runtime": {"version": runtime, "tag": runtime},
            }),
            encoding="utf-8",
        )

    def workflow_text(self) -> str:
        return (
            "jobs:\n  gate:\n    steps:\n"
            "      - uses: actions/checkout@v7\n"
            "      - uses: actions/setup-python@v7\n"
            "        with:\n"
            '          python-version: "3.15.2"\n'
            "      - uses: taiki-e/install-action@v2.90.12\n"
            "        with:\n"
            "          tool: cargo-demo@1.2.3\n"
            "      - run: python3 -m pip install -r scripts/ci-python-requirements.txt\n"
        )

    def write_workflow(self, text: str) -> None:
        (self.root / ".github/workflows/gate.yml").write_text(
            text, encoding="utf-8"
        )

    def write_properties(self) -> None:
        (self.root / "android/toolchain.properties").write_text(
            "java.major=21\n"
            "java.bootstrap.version=21.0.13.1+2\n"
            "java.bootstrap.directory=jdk-21.0.13.1+2\n"
            "android.ndk.version=30.0.16248370\n"
            "android.sdk.platform=37.2\n"
            "android.cmdline.tools.version=23.0\n"
            "android.cmdline.tools.revision=16111833\n"
            "android.build.tools=37.0.0\n"
            "android.platform.tools.revision=37.0.3\n"
            "android.emulator.api=36\n"
            "android.emulator.image=default;x86_64\n"
            "android.emulator.revision=37.3.10\n"
            "android.emulator.image.revision=2\n",
            encoding="utf-8",
        )

    def write_wrapper(self, version: str) -> None:
        (self.root / "android/gradle/wrapper/gradle-wrapper.properties").write_text(
            "distributionBase=GRADLE_USER_HOME\n"
            f"distributionUrl=https\\://services.gradle.org/distributions/"
            f"gradle-{version}-bin.zip\n",
            encoding="utf-8",
        )

    def write_build(self, agp: str) -> None:
        (self.root / "android/build.gradle.kts").write_text(
            "plugins {\n"
            f'    id("com.android.application") version "{agp}" apply false\n'
            '    id("org.jetbrains.kotlin.jvm") version "2.4.21" apply false\n'
            '    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21" apply false\n'
            '    id("org.jlleitschuh.gradle.ktlint") version "14.2.0" apply false\n'
            '    id("io.gitlab.arturbosch.detekt") version "1.23.8" apply false\n'
            "}\n",
            encoding="utf-8",
        )

    def write_app_build(self) -> None:
        (self.root / "android/app/build.gradle.kts").write_text(
            "dependencies {\n"
            "    implementation(platform(libs.compose.bom))\n"
            "    implementation(\"androidx.compose.ui:ui\")\n"
            "}\n",
            encoding="utf-8",
        )

    def write_sibling_builds(self) -> None:
        for relative in (
            "android/bevy-host/build.gradle.kts",
            "android/core-host-tests/build.gradle.kts",
        ):
            (self.root / relative).write_text(
                "dependencies {\n"
                "    implementation(platform(libs.compose.bom))\n"
                "}\n",
                encoding="utf-8",
            )

    def write_version_catalog(self) -> None:
        (self.root / "android/gradle/libs.versions.toml").write_text(
            "[versions]\n"
            'compose-bom = "2026.11.01"\n\n'
            "[libraries]\n"
            "compose-bom = { module = \"androidx.compose:compose-bom\","
            " version.ref = \"compose-bom\" }\n"
            "material3 = { module = \"androidx.compose.material3:material3\" }\n"
            "material3-wsc = { module = \"androidx.compose.material3:material3-window-size-class\" }\n",
            encoding="utf-8",
        )

    def default_ledger(self) -> dict:
        return {
            "schema": 1,
            "review_policy": {
                "offline": True,
                "max_review_days": MAX_REVIEW_DAYS,
                "latest_source": (
                    "Manual upstream release review; the guard never uses"
                    " the network."
                ),
            },
            "sources": {
                "root_cargo": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "demo": {
                            "package": "demo",
                            "declared": "1.2",
                            "lock": "1.2.3",
                            "latest_reviewed": "1.2.3",
                        },
                        "demo_member": {
                            "package": "demo_member",
                            "declared": "1",
                            "lock": "1.0.0",
                            "latest_reviewed": "1.0.0",
                        },
                    },
                },
                "android_driver": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "demo": {
                            "package": "demo",
                            "declared": "1",
                            "lock": "1.2.3",
                            "latest_reviewed": "1.2.3",
                        }
                    },
                    "reviewed_transitive": {
                        "blake3": {
                            "lock": "1.8.9",
                            "latest_reviewed": "1.8.9",
                        }
                    },
                },
                "lumen_tools": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        f"{tool}/demo": {
                            "package": "demo",
                            "declared": "1",
                            "lock": "1.2.3",
                            "latest_reviewed": "1.2.3",
                        }
                        for tool in ("flag-renderer", "ui-preview")
                    },
                },
                "ci": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "runtime": {
                        "declared": "3.15.2",
                        "lock": "3.15.2",
                        "latest_reviewed": "3.15.2",
                    },
                    "requirements": {
                        "demo": {
                            "declared": "==1.2.3",
                            "lock": "1.2.3",
                            "latest_reviewed": "1.2.3",
                        }
                    },
                    "actions": {
                        "actions/checkout": {
                            "declared": "v7",
                            "lock": "v7",
                            "latest_reviewed": "v7",
                        },
                        "actions/setup-python": {
                            "declared": "v7",
                            "lock": "v7",
                            "latest_reviewed": "v7",
                        },
                        "taiki-e/install-action": {
                            "declared": "v2.90.12",
                            "lock": "v2.90.12",
                            "latest_reviewed": "v2.90.12",
                        },
                    },
                    "tools": {
                        "cargo-demo": {
                            "declared": "1.2.3",
                            "lock": "1.2.3",
                            "latest_reviewed": "1.2.3",
                        },
                    },
                },
                "bin_tools": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "cargo-apk": {
                            "package": "cargo-apk",
                            "declared": "0.10.0",
                            "lock": "0.10.0",
                            "latest_reviewed": "0.10.0",
                        },
                        "cargo-xwin": {
                            "package": "cargo-xwin",
                            "declared": "0.24.2",
                            "lock": "0.24.2",
                            "latest_reviewed": "0.24.2",
                        },
                    },
                },
                "engine_assets": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "mihomo": {
                            "declared": "v1.19.34",
                            "lock": "v1.19.34",
                            "latest_reviewed": "v1.19.34",
                        },
                        "sing-box": {
                            "declared": "v1.14.7",
                            "lock": "v1.14.7",
                            "latest_reviewed": "v1.14.7",
                        },
                    },
                },
                "packaging_tools": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "appimage-runtime": {
                            "declared": "20251108",
                            "lock": "20251108",
                            "latest_reviewed": "20251108",
                        },
                        "appimagetool": {
                            "declared": "1.9.1",
                            "lock": "1.9.1",
                            "latest_reviewed": "1.9.1",
                        },
                        "nsis": {
                            "declared": "3.13",
                            "lock": "3.13",
                            "latest_reviewed": "3.13",
                        },
                    },
                },
                "android_toolchain": {
                    "reviewed_by": "self-test",
                    "reviewed_at": "2026-10-01",
                    "review_by": "2027-03-01",
                    "entries": {
                        "jdk": {
                            "declared": "21.0.13.1+2",
                            "lock": "21.0.13.1+2",
                            "latest_reviewed": "21.0.13.1+2",
                        },
                        "ndk": {
                            "declared": "30.0.16248370",
                            "lock": "30.0.16248370",
                            "latest_reviewed": "30.0.16248370",
                        },
                        "cmdline_tools": {
                            "declared": "23.0",
                            "lock": "23.0",
                            "latest_reviewed": "23.0",
                        },
                        "cmdline_tools_revision": {
                            "declared": "16111833",
                            "lock": "16111833",
                            "latest_reviewed": "16111833",
                        },
                        "sdk_platform": {
                            "declared": "37.2",
                            "lock": "37.2",
                            "latest_reviewed": "37.2",
                        },
                        "build_tools": {
                            "declared": "37.0.0",
                            "lock": "37.0.0",
                            "latest_reviewed": "37.0.0",
                        },
                        "platform_tools": {
                            "declared": "37.0.3",
                            "lock": "37.0.3",
                            "latest_reviewed": "37.0.3",
                        },
                        "emulator": {
                            "declared": "37.3.10",
                            "lock": "37.3.10",
                            "latest_reviewed": "37.3.10",
                        },
                        "emulator_image": {
                            "declared": "2",
                            "lock": "2",
                            "latest_reviewed": "2",
                        },
                        "gradle": {
                            "declared": "9.7.1",
                            "lock": "9.7.1",
                            "latest_reviewed": "9.7.1",
                        },
                        "agp": {
                            "declared": "9.3.3",
                            "lock": "9.3.3",
                            "latest_reviewed": "9.3.3",
                        },
                        "kotlin": {
                            "declared": "2.4.21",
                            "lock": "2.4.21",
                            "latest_reviewed": "2.4.21",
                        },
                        "ktlint": {
                            "declared": "14.2.0",
                            "lock": "14.2.0",
                            "latest_reviewed": "14.2.0",
                        },
                        "detekt": {
                            "declared": "1.23.8",
                            "lock": "1.23.8",
                            "latest_reviewed": "1.23.8",
                        },
                        "compose-bom": {
                            "declared": "2026.11.01",
                            "lock": "2026.11.01",
                            "latest_reviewed": "2026.11.01",
                        },
                    },
                },
            },
            "allowlist": [],
        }

    def ledger(self) -> dict:
        return json.loads(
            (self.root / LEDGER).read_text(encoding="utf-8")
        )

    def write_ledger(self, ledger: dict) -> None:
        (self.root / LEDGER).write_text(
            json.dumps(ledger, indent=2) + "\n", encoding="utf-8"
        )

    def check(self) -> list[str]:
        return check_tree(self.root, today=date(2026, 12, 2))


def _fixture() -> _Fixture:
    return _Fixture()


def _write_report(path: str, report: dict[str, object]) -> None:
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if path == "-":
        print(text, end="")
        return
    destination = Path(path)
    if destination.parent != Path("."):
        destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text(text, encoding="utf-8")
    print(f"dependency freshness guard: report written to {destination}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--mode", choices=("report", "enforce"), default="report")
    parser.add_argument(
        "--report",
        nargs="?",
        const="-",
        metavar="PATH",
        help="emit a JSON report; without PATH, write it to stdout",
    )
    arguments = parser.parse_args()

    if arguments.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(
            DependencyFreshnessSelfTest
        )
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        passed = result.testsRun - len(result.failures) - len(result.errors)
        print(
            f"dependency freshness guard: self-test {passed}/{result.testsRun} passed"
        )
        return 0 if result.wasSuccessful() else 1

    problems = check_tree(REPO_ROOT)
    for problem in problems:
        print(f"dependency freshness guard: {problem}", file=sys.stderr)
    summary = _summary(REPO_ROOT)
    summary_line = (
        "dependency freshness guard:"
        f" sources={summary['sources']}"
        f" entries={summary['entries']}"
        f" allowlist={summary['allowlist']}"
        f" findings={len(problems)}"
    )
    print(
        summary_line,
        file=sys.stderr if arguments.report == "-" else sys.stdout,
    )
    if arguments.report:
        _write_report(
            arguments.report,
            _report(REPO_ROOT, problems, date.today()),
        )
    return 1 if problems and arguments.mode == "enforce" else 0


if __name__ == "__main__":
    raise SystemExit(main())
