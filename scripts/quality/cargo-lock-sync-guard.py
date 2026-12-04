#!/usr/bin/env python3
"""Every committed Cargo.lock must agree with the crates it builds from source.

`release: MusicFrog 0.70.0` (ae28d69e) bumped the workspace to 0.70.0 and
rewrote `android/bevy-host/driver/Cargo.lock`, but left the six path
dependencies of that lock pinned at 0.68.7. Nothing noticed: the driver lives
outside the workspace, so the root lock was correct, and the Android Bevy
flavor was only built by `release.yml` -- which had not run since. The build
died on the first cargo invocation:

    error: cannot update the lock file ... because --locked was passed

That is a release-blocking failure discovered by building, not by a gate. A
`--locked` build cannot proceed while a committed lock names a version that no
longer exists on disk, and no amount of compiling the workspace proves it,
because the workspace never resolves that lock.

This guard resolves the question the compiler will ask, without asking the
compiler. A lock entry with no `source` is built from a local path, so its
version must equal the version in that path's `Cargo.toml`. A mismatch is not
staleness to tolerate; it is an unbuildable release leg.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

TRACKED_MANIFESTS = "git ls-files -z -- *Cargo.toml"
TRACKED_LOCKS = "git ls-files -z -- *Cargo.lock"


def _read_table(path: Path) -> dict:
    with path.open("rb") as handle:
        return tomllib.load(handle)


def workspace_inherited_version(manifest: dict, root_table: dict) -> str | None:
    """Resolve `version.workspace = true` against [workspace.package]."""
    package = manifest.get("package", {})
    if not isinstance(package, dict):
        return None
    version = package.get("version")
    if isinstance(version, str) and version.strip():
        return version.strip()
    # `version.workspace = true` parses as the table {'workspace': True}, not as
    # a bare True: judging only the scalar form made this guard read every
    # inheriting crate as unknown and pass the whole repository vacuously.
    inherits = (
        version is True
        or version == "workspace"
        or (isinstance(version, dict) and version.get("workspace") is True)
    )
    if inherits:
        table = root_table.get("workspace", {}).get("package", {})
        inherited = table.get("version")
        return inherited.strip() if isinstance(inherited, str) else None
    return None


def local_package_versions(root: Path, manifests: list[str]) -> dict[str, str]:
    """Map package name -> version for every crate that is built from a path."""
    root_table = {}
    if (root / "Cargo.toml").is_file():
        root_table = _read_table(root / "Cargo.toml")
    versions: dict[str, str] = {}
    for relative in manifests:
        path = root / relative
        if not path.is_file():
            continue
        try:
            manifest = _read_table(path)
        except (tomllib.TOMLDecodeError, OSError):
            continue
        version = workspace_inherited_version(manifest, root_table)
        name = manifest.get("package", {}).get("name")
        if isinstance(name, str) and isinstance(version, str):
            versions[name] = version
    return versions


def local_package_versions_from(
    packages: dict[str, object], root_table: dict
) -> dict[str, str]:
    """Same mapping from name -> {'package': ...} tables, for tests and callers."""
    versions: dict[str, str] = {}
    for name, package in packages.items():
        version = workspace_inherited_version({"package": package}, root_table)
        if isinstance(version, str):
            versions[name] = version
    return versions


def lock_entries(lock: Path) -> list[dict]:
    """Parse `[[package]]` blocks. An entry without `source` is a path package."""
    if not lock.is_file():
        return []
    try:
        parsed = tomllib.loads(lock.read_text(encoding="utf-8"))
    except (tomllib.TOMLDecodeError, OSError):
        return []
    entries = parsed.get("package", [])
    return entries if isinstance(entries, list) else []


def drift_problems(lock: Path, entries: list[dict], local: dict[str, str]) -> list[str]:
    """Report path packages whose locked version no longer exists on disk."""
    problems: list[str] = []
    for entry in entries:
        if not isinstance(entry, dict) or entry.get("source"):
            continue
        name = entry.get("name")
        locked = entry.get("version")
        if not isinstance(name, str) or not isinstance(locked, str):
            continue
        actual = local.get(name)
        if actual is None:
            # A path package outside the tracked manifests (a vendored or
            # generated crate): this guard has no authority to judge it.
            continue
        if actual != locked:
            problems.append(
                f"{lock}: {name} is locked at {locked} but the on-disk manifest "
                f"says {actual}; a `--locked` build fails because no {locked} "
                "exists to resolve, so this release leg cannot be built at all"
            )
    return problems


def tracked_paths(root: Path, command: str) -> list[str]:
    result = subprocess.run(
        command.split(), cwd=root, capture_output=True, check=False
    )
    if result.returncode != 0:
        return []
    return [item.decode("utf-8", "replace") for item in result.stdout.split(b"\0") if item]


def repository_problems(root: Path) -> list[str]:
    manifests = tracked_paths(root, TRACKED_MANIFESTS)
    locks = tracked_paths(root, TRACKED_LOCKS)
    if not manifests:
        return ["cannot enumerate tracked Cargo.toml files: is this a git checkout?"]
    if not locks:
        return ["no tracked Cargo.lock found; a release build needs a committed lock"]
    local = local_package_versions(root, manifests)
    problems: list[str] = []
    for relative in locks:
        lock = root / relative
        problems.extend(drift_problems(lock, lock_entries(lock), local))
    return problems


class Fixture(unittest.TestCase):
    def setUp(self) -> None:
        self.local = {"infiltrator-contract": "0.70.0", "helper": "1.2.3"}

    @staticmethod
    def _entry(name: str, version: str, source: str | None = None) -> dict:
        entry = {"name": name, "version": version}
        if source:
            entry["source"] = source
        return entry

    def test_a_matching_path_package_passes(self) -> None:
        entries = [self._entry("infiltrator-contract", "0.70.0")]
        self.assertEqual(drift_problems(Path("x.lock"), entries, self.local), [])

    def test_a_stale_path_package_is_rejected(self) -> None:
        entries = [self._entry("infiltrator-contract", "0.68.7")]
        problems = drift_problems(Path("driver/Cargo.lock"), entries, self.local)
        self.assertEqual(len(problems), 1)
        self.assertIn("0.68.7", problems[0])
        self.assertIn("0.70.0", problems[0])
        self.assertIn("--locked", problems[0])

    def test_a_registry_package_is_never_judged(self) -> None:
        # serde 1.0.0 on crates.io is not a path crate: its version belongs to
        # the registry, and comparing it to a manifest would invent findings.
        entries = [self._entry("serde", "1.0.0", "registry+https://github.com/rust-lang/crates.io-index")]
        self.assertEqual(drift_problems(Path("x.lock"), entries, self.local), [])

    def test_an_unknown_path_package_is_left_alone(self) -> None:
        entries = [self._entry("vendored-thing", "9.9.9")]
        self.assertEqual(drift_problems(Path("x.lock"), entries, self.local), [])

    def test_inheriting_the_workspace_version(self) -> None:
        manifest = {"package": {"name": "crate-a", "version": True}}
        root_table = {"workspace": {"package": {"version": "0.70.0"}}}
        self.assertEqual(workspace_inherited_version(manifest, root_table), "0.70.0")

    def test_toml_desugars_workspace_inheritance_as_a_table(self) -> None:
        """Regression for the guard's own bug.

        tomllib reads `version.workspace = true` as {'workspace': True}. If that
        shape is treated as "no version", every inheriting crate becomes unknown
        to `local_package_versions`, no lock entry is ever compared, and the
        guard passes while the release leg stays unbuildable -- a gate that is
        green for the reason it exists to forbid.
        """
        manifest = {"package": {"name": "crate-a", "version": {"workspace": True}}}
        root_table = {"workspace": {"package": {"version": "0.70.0"}}}
        self.assertEqual(workspace_inherited_version(manifest, root_table), "0.70.0")
        entries = [self._entry("crate-a", "0.68.7")]
        local = local_package_versions_from(
            {"crate-a": {"name": "crate-a", "version": {"workspace": True}}}, root_table
        )
        self.assertEqual(local["crate-a"], "0.70.0")
        self.assertEqual(len(drift_problems(Path("x.lock"), entries, local)), 1)

    def test_a_literal_version_wins_over_inheritance(self) -> None:
        manifest = {"package": {"name": "crate-a", "version": "0.1.0"}}
        self.assertEqual(workspace_inherited_version(manifest, {}), "0.1.0")

    def test_a_manifest_without_a_package_is_skipped(self) -> None:
        self.assertIsNone(workspace_inherited_version({"workspace": {}}, {}))

    def test_the_live_repository_is_in_sync(self) -> None:
        """The shipped state must satisfy the rule, not just the fixtures."""
        self.assertEqual(repository_problems(ROOT), [])


def self_test() -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Fixture)
    return 0 if unittest.TextTestRunner(verbosity=1).run(suite).wasSuccessful() else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    problems = repository_problems(args.root)
    if problems:
        for problem in problems:
            print(f"cargo lock sync guard: {problem}", file=sys.stderr)
        return 1
    print(
        "cargo lock sync guard: every committed Cargo.lock resolves its path "
        "crates at the versions that exist on disk"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
