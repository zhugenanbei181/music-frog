#!/usr/bin/env python3
"""Keep each Android renderer inside its own optional, client-only UI graph."""

from __future__ import annotations

import argparse
from pathlib import Path
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[2]
ANDROID = 'cfg(target_os = "android")'
PRODUCTS = {"nsh": "nsh-android", "slint": "slint"}


def features_problems(manifest: dict) -> list[str]:
    issues: list[str] = []
    features = manifest.get("features", {})
    if set(features) != {"default", "nsh-ui", "slint-ui"} or features.get("default") != []:
        issues.append("Android host must have exactly two opt-in UI features")
    deps = manifest.get("target", {}).get(ANDROID, {}).get("dependencies", {})
    for product, runtime in PRODUCTS.items():
        ui = f"infiltrator-{product}"
        if set(features.get(f"{product}-ui", [])) != {f"dep:{ui}", f"dep:{runtime}"}:
            issues.append(f"{product}-ui must enable only {ui} and {runtime}")
        for name in (ui, runtime):
            if name in manifest.get("dependencies", {}) or not deps.get(name, {}).get("optional"):
                issues.append(f"{name} must be an optional Android target dependency")
        entry = deps.get(ui, {})
        if entry.get("default-features") is not False or entry.get("features"):
            issues.append(f"{ui} must not enable desktop/demo features")
    if deps.get("nsh-android", {}).get("package") != "nsh-platform-android":
        issues.append("NSH must link the official Android platform crate")
    if "backend-android-activity-06" not in deps.get("slint", {}).get("features", []):
        issues.append("Slint must link the Android NativeActivity backend")
    return issues


def manifest_problems(root: Path) -> list[str]:
    def read_toml(name: str) -> dict:
        return tomllib.loads((root / name).read_text(encoding="utf-8"))

    host = read_toml("crates/infiltrator-android/Cargo.toml")
    issues = features_problems(host)
    for product in PRODUCTS:
        ui = read_toml(f"crates/infiltrator-{product}/Cargo.toml")
        for deps in [ui["dependencies"], ui.get("target", {}).get(ANDROID, {}).get("dependencies", {})]:
            for name in ("infiltrator-desktop", "infiltrator-application", "infiltrator-composition"):
                if name in deps and not deps[name].get("optional"):
                    issues.append(f"{product} Android surface must not own {name}")
    crate = host["target"][ANDROID]["dependencies"].get("nsh-android", {})
    pins = [p for p in read_toml("Cargo.lock")["package"] if p["name"] == "nsh-platform-android"]
    if len(pins) != 1 or not pins[0].get("checksum") or crate.get("version") != "=" + pins[0]["version"]:
        issues.append("NSH Java runtime and Rust backend must share one exact, checksummed Cargo.lock pin")
    return issues


def entry_problems(root: Path) -> list[str]:
    issues: list[str] = []
    checks = {
        "crates/infiltrator-android/src/lib.rs": (
            'feature = "nsh-ui", feature = "slint-ui"', "compile_error!", "android::init(app)",
            "run_with_host(Arc::new(slint_host::AndroidSlintHost))",
        ),
        "crates/infiltrator-android/src/nsh_host.rs": (
            "nsh_android::main!", "queue_host(Arc::new(AndroidNshHost))", "Root::of::<infiltrator_nsh::App>()",
        ),
        "android/app/src/nsh/java/com/musicfrog/infiltrator/NshActivity.kt": (
            "NshView(this)", "surface.runRustApp(", "surface.destroy()",
        ),
        "android/app/src/slint/java/com/musicfrog/infiltrator/SlintActivity.kt": (
            "typealias PlatformActivity = NativeActivity", "super.surfaceCreated(holder)",
        ),
        "android/app/build.gradle.kts": (
            'if (product == "nsh")', "GenerateNshRuntime::outputDirectory", "prepare_nsh_runtime.py",
        ),
    }
    for name, expected in checks.items():
        source = (root / name).read_text(encoding="utf-8")
        for item in expected:
            if item not in source:
                issues.append(f"{name}: missing Android runtime wiring: {item}")
    for name in ("android/settings.gradle.kts", "android/app/build.gradle.kts"):
        source = (root / name).read_text(encoding="utf-8")
        for token in (":bevy-host", "androidx.compose", "composeImplementation"):
            if token in source:
                issues.append(f"{name}: retired runtime {token}")
    return issues


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        import unittest
        tests = unittest.defaultTestLoader.discover(str(Path(__file__).parent / "tests"), "test_android_ui_dependency_guard.py")
        return 0 if unittest.TextTestRunner().run(tests).wasSuccessful() else 1
    issues = manifest_problems(ROOT) + entry_problems(ROOT)
    for issue in issues:
        print(f"VIOLATION: {issue}", file=sys.stderr)
    if not issues:
        print("Android renderer isolation: NSH and Slint use distinct opt-in backends")
    return int(bool(issues))


if __name__ == "__main__":
    sys.exit(main())
