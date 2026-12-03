#!/usr/bin/env python3
"""Guard the workspace product version's live identity copies.

The workspace package version is the only product-version owner. Slint receives
the typed value through `ProductVersion::SEMVER`, while lockfiles, migration
examples, and installer templates must agree with the current workspace
version. The guard intentionally ignores historical TODO prose and release
notes.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import tempfile
import tomllib


ROOT = pathlib.Path(__file__).resolve().parents[2]
WORKSPACE_VERSION = re.compile(r'\bversion\s*=\s*"(?P<version>\d+\.\d+\.\d+)"')
SLINT_VERSION_DEFAULT = re.compile(
    r'out\s+property\s*<string>\s+version\s*:\s*"(?P<version>\d+\.\d+\.\d+)"'
)
PRODUCT_VERSION_LITERAL = re.compile(
    r'product-version\s*:\s*"(?P<version>\d+\.\d+\.\d+)"'
)
MIGRATION_VERSION = re.compile(
    r'infiltrator-ports\s*=\s*\{\s*version\s*=\s*"(?P<version>\d+\.\d+\.\d+)"'
)
NSIS_DISPLAY_VERSION = re.compile(
    r'WriteRegStr\s+HKLM\s+"\$\{ARP_KEY\}"\s+"DisplayVersion"\s+(?P<value>\S+)'
)


def workspace_version(root: pathlib.Path) -> str:
    with (root / "Cargo.toml").open("rb") as stream:
        document = tomllib.load(stream)
    return str(document["workspace"]["package"]["version"])


def cargo_member_versions(root: pathlib.Path) -> dict[str, str]:
    with (root / "Cargo.toml").open("rb") as stream:
        document = tomllib.load(stream)
    result: dict[str, str] = {}
    for member in document["workspace"]["members"]:
        manifest_path = root / member / "Cargo.toml"
        if not manifest_path.is_file():
            continue
        with manifest_path.open("rb") as stream:
            manifest = tomllib.load(stream)
        package = manifest.get("package", {})
        name = package.get("name")
        if not name:
            continue
        version = package.get("version")
        result[str(name)] = (
            workspace_version(root) if version == {"workspace": True} else str(version)
        )
    return result


def lock_versions(root: pathlib.Path) -> dict[str, set[str]]:
    with (root / "Cargo.lock").open("rb") as stream:
        document = tomllib.load(stream)
    result: dict[str, set[str]] = {}
    for package in document.get("package", []):
        result.setdefault(str(package["name"]), set()).add(str(package["version"]))
    return result


def check(root: pathlib.Path) -> list[str]:
    expected = workspace_version(root)
    problems: list[str] = []

    identity = root / "crates/infiltrator-slint/ui/components/product-identity.slint"
    identity_text = identity.read_text(encoding="utf-8")
    if SLINT_VERSION_DEFAULT.search(identity_text):
        problems.append(f"{identity}: carries a product version literal")
    if 'out property <string> version: "";' not in identity_text:
        problems.append(f"{identity}: must expose an empty non-authoritative default")

    projection = root / "crates/infiltrator-slint/src/lumen_projection.rs"
    if "ProductVersion::SEMVER" not in projection.read_text(encoding="utf-8"):
        problems.append(f"{projection}: does not inject ProductVersion::SEMVER")

    for path in sorted((root / "crates/infiltrator-slint/ui").rglob("*.slint")):
        matches = PRODUCT_VERSION_LITERAL.findall(path.read_text(encoding="utf-8"))
        if matches:
            problems.append(
                f"{path}: product-version property has literal defaults {sorted(set(matches))}"
            )

    migration = root / "docs/MIGRATION_GUIDE.md"
    for match in MIGRATION_VERSION.finditer(migration.read_text(encoding="utf-8")):
        if match.group("version") != expected:
            problems.append(
                f"{migration}: migration dependency version {match.group('version')}"
                f" != workspace version {expected}"
            )

    for path in sorted((root / "packaging/windows/nsis").glob("*.nsi")):
        for match in NSIS_DISPLAY_VERSION.finditer(path.read_text(encoding="utf-8")):
            if match.group("value").strip('"') != "${VERSION}":
                problems.append(
                    f"{path}: DisplayVersion must use the VERSION define"
                )

    members = cargo_member_versions(root)
    locked = lock_versions(root)
    for name, version in members.items():
        if version not in locked.get(name, set()):
            problems.append(
                f"Cargo.lock: workspace package {name} lacks manifest version {version}"
            )

    return problems


def self_test() -> int:
    with tempfile.TemporaryDirectory() as directory:
        root = pathlib.Path(directory)
        (root / "crates/infiltrator-slint/ui/components").mkdir(parents=True)
        (root / "crates/infiltrator-slint/src").mkdir(parents=True)
        (root / "packaging/windows/nsis").mkdir(parents=True)
        (root / "docs").mkdir()
        (root / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "1.2.3"\n'
            '[workspace]\nmembers = ["crates/infiltrator-slint"]\n',
            encoding="utf-8",
        )
        (root / "crates/infiltrator-slint/Cargo.toml").parent.mkdir(
            parents=True, exist_ok=True
        )
        (root / "crates/infiltrator-slint/Cargo.toml").write_text(
            '[package]\nname = "demo-slint"\nversion.workspace = true\n',
            encoding="utf-8",
        )
        (root / "Cargo.lock").write_text(
            'version = 4\n\n[[package]]\nname = "demo-slint"\nversion = "1.2.3"\n',
            encoding="utf-8",
        )
        (root / "crates/infiltrator-slint/ui/components/product-identity.slint").write_text(
            'export global ProductIdentity { out property <string> version: ""; }\n',
            encoding="utf-8",
        )
        (root / "crates/infiltrator-slint/src/lumen_projection.rs").write_text(
            "ProductVersion::SEMVER\n", encoding="utf-8"
        )
        (root / "docs/MIGRATION_GUIDE.md").write_text(
            'infiltrator-ports = { version = "1.2.3", path = "../../crates/infiltrator-ports" }\n',
            encoding="utf-8",
        )
        (root / "packaging/windows/nsis/demo.nsi").write_text(
            'WriteRegStr HKLM "${ARP_KEY}" "DisplayVersion" ${VERSION}\n',
            encoding="utf-8",
        )
        if check(root):
            return 1
        (root / "crates/infiltrator-slint/ui/components/product-identity.slint").write_text(
            'export global ProductIdentity { out property <string> version: "1.2.3"; }\n',
            encoding="utf-8",
        )
        if not check(root):
            return 1
    print("product-version guard: self-test passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--mode", choices=("report", "enforce"), default="enforce")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    problems = check(ROOT)
    if not problems:
        print(f"product-version guard: OK ({workspace_version(ROOT)})")
        return 0
    for problem in problems:
        print(f"VIOLATION: {problem}", file=sys.stderr)
    return 1 if args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
