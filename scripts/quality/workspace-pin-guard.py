#!/usr/bin/env python3
"""Enforce the supported UI set and exact UI runtime pins in Cargo manifests."""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]
def load(rel: str) -> dict:
    return tomllib.loads((ROOT / rel).read_text(encoding="utf-8"))


def collect_violations() -> list[str]:
    violations: list[str] = []

    root = load("Cargo.toml")
    members = root.get("workspace", {}).get("members", [])
    for product in ("nsh", "slint"):
        member = f"crates/infiltrator-{product}"
        if member not in members:
            violations.append(f"missing desktop product: {member}")
    for member in members:
        if "bevy" in member or "iced" in member:
            violations.append(f"retired UI member: {member}")
    deps = root["workspace"]["dependencies"]
    shell = load("crates/infiltrator-nsh/Cargo.toml")
    android = load("crates/infiltrator-android/Cargo.toml")
    def pin(name, spec):
        version = spec.get("version", "") if isinstance(spec, dict) else spec
        if not isinstance(version, str) or not re.fullmatch(r"=\d+\.\d+\.\d+", version):
            violations.append(f"{name} is not exactly pinned: {version!r}")
        return version

    slint = pin("slint", deps.get("slint"))
    if pin("slint-build", deps.get("slint-build")) != slint:
        violations.append("Slint runtime/build versions diverged")
    nsh = pin("nsh-core", shell["dependencies"].get("nsh-core"))
    for crate in (shell, android):
        for table in [crate, *crate.get("target", {}).values()]:
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                for alias, spec in table.get(section, {}).items():
                    name = spec.get("package", alias) if isinstance(spec, dict) else alias
                    if name.startswith("nsh-") and pin(name, spec) != nsh:
                        violations.append(f"{name} must match the NSH runtime")
    for ui in ("nsh", "slint"):
        if f"{ui}-ui" not in android.get("features", {}):
            violations.append(f"Android is missing the {ui}-ui feature")
    return violations


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("report", "enforce"), default="report")
    args = parser.parse_args()

    violations = collect_violations()
    if not violations:
        print("workspace-pin-guard: OK")
        return 0
    for violation in violations:
        print(f"workspace-pin-guard: {violation}", file=sys.stderr)
    print(f"workspace-pin-guard: violations={len(violations)}", file=sys.stderr)
    return 1 if args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
