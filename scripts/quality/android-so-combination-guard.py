#!/usr/bin/env python3
"""Verify Android UI packaging hooks and inspect the actual linked JNI host."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
BUILD_GRADLE = Path("android/app/build.gradle.kts")
PRODUCT_PROPERTIES = Path("product-identity.properties")
SUPPORTED_ABIS = ("arm64-v8a", "x86_64")
HOST = "libinfiltrator_android.so"
# Application-provided libraries, excluding transitive AAR libraries such as JNA.
FLAVOR_REQUIRED_SO = {flavor: {HOST, "libmihomo.so"} for flavor in ("nsh", "slint")}
NSH_ENTRY = "Java_com_longbridge_nsh_Native_runRust"
NSH_CREATE = "Java_com_longbridge_nsh_Native_create"
SLINT_ENTRY = "ANativeActivity_onCreate"
REQUIRED_SYMBOLS = {
    "nsh": {NSH_ENTRY, NSH_CREATE, "JNI_OnLoad"},
    "slint": {SLINT_ENTRY},
}


def gradle_problems(content: str) -> list[str]:
    problems = []
    if ":bevy-host" in content or "libnsh.so" in content:
        problems.append("both products must link inside the shared host, never a second UI driver")
    for flavor in FLAVOR_REQUIRED_SO:
        title = flavor.capitalize()
        task = f"build{title}AndroidRust"
        block = re.search(rf'tasks.register<Exec>\("{task}"\)\s*\{{([^}}]*)\}}', content)
        if not block or f'android-slint-build.sh").absolutePath, "{flavor}"' not in block[1]:
            problems.append(f"{task} must build the {flavor} bridge")
        hook = f'name.startsWith("merge{title}") && name.endsWith("JniLibFolders")'
        binding = re.search(re.escape(hook) + r"\)\s*\{([^}]*)\}", content)
        if not binding or binding[1].strip() != f"dependsOn({task})":
            problems.append(f"only {task} can be bound to merge{title}*JniLibFolders")
    if 'tasks.register<Copy>("prepareMihomoAsset")' not in content or 'mustRunAfter("cargoBuild")' not in content:
        problems.append("the locked Mihomo asset must be prepared after cargoBuild")
    if '"generated/lockedJniLibs"' not in content:
        problems.append("the shared source set must exclude stale src/main native products")
    return problems


def product_identity_problems(content: str) -> list[str]:
    match = re.search(r"^android\.products=([^\r\n]+)", content, re.MULTILINE)
    if not match or sorted(match.group(1).split(",")) != sorted(FLAVOR_REQUIRED_SO):
        return ["android.products must declare exactly nsh and slint"]
    return []


def so_boundary_problems(flavor: str, so_names: set[str]) -> list[str]:
    if flavor not in FLAVOR_REQUIRED_SO:
        return [f"Unknown Android flavor: {flavor}"]
    problems = []
    expected = FLAVOR_REQUIRED_SO[flavor]
    if missing := expected - so_names:
        problems.append(f"Flavor {flavor} is missing required native libraries: {sorted(missing)}")
    if extra := so_names - expected:
        problems.append(f"Flavor {flavor} contains unexpected native libraries: {sorted(extra)}")
    return problems


def native_symbol_boundary_problems(flavor: str, symbols: set[str]) -> list[str]:
    if flavor not in REQUIRED_SYMBOLS:
        return [f"Unknown Android flavor: {flavor}"]
    problems = []
    for missing in sorted(REQUIRED_SYMBOLS[flavor] - symbols):
        problems.append(f"{flavor} {HOST} must export {missing}")
    forbidden = {SLINT_ENTRY} if flavor == "nsh" else {NSH_ENTRY, NSH_CREATE}
    for extra in sorted(forbidden & symbols):
        problems.append(f"{flavor} {HOST} must not export {extra}")
    return problems


def linked_host_problems(flavor: str, host: Path, nm: Path) -> list[str]:
    if host.name != HOST or host.parent.name not in SUPPORTED_ABIS or not host.is_file():
        return [f"Invalid Android host path: {host}"]
    try:
        result = subprocess.run(
            [str(nm), "--dynamic", "--defined-only", "--format=just-symbols", str(host)],
            text=True, capture_output=True, check=True,
        )
    except (OSError, subprocess.CalledProcessError) as exc:
        return [f"Unable to inspect Android host exports: {exc}"]
    return native_symbol_boundary_problems(flavor, set(result.stdout.split()))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--flavor", choices=FLAVOR_REQUIRED_SO)
    parser.add_argument("--host-library", type=Path)
    parser.add_argument("--nm", type=Path)
    args = parser.parse_args()
    if args.self_test:
        import unittest
        tests = unittest.defaultTestLoader.discover(str(Path(__file__).parent / "tests"), "test_android_so_combination_guard.py")
        return 0 if unittest.TextTestRunner().run(tests).wasSuccessful() else 1
    if args.flavor or args.host_library or args.nm:
        if not (args.flavor and args.host_library and args.nm):
            parser.error("linked checks require --flavor, --host-library and --nm")
        problems = linked_host_problems(args.flavor, args.host_library, args.nm)
    else:
        problems = gradle_problems((ROOT / BUILD_GRADLE).read_text(encoding="utf-8"))
        problems.extend(product_identity_problems((ROOT / PRODUCT_PROPERTIES).read_text(encoding="utf-8")))
    for problem in problems:
        print(f"VIOLATION: {problem}", file=sys.stderr)
    if not problems:
        print("Android host exports verified" if args.flavor else "Android native build hooks verified")
    return int(bool(problems))


if __name__ == "__main__":
    sys.exit(main())
