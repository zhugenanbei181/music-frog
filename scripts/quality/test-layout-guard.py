#!/usr/bin/env python3
"""Check both product test trees without importing either renderer.

NSH uses inline unit tests and Cargo integration targets; Slint also mounts
test modules by path. Neither product may depend on the other product's
fixtures, silently drop its interaction entry point, or resurrect mod.rs.
"""

from __future__ import annotations

import argparse
import re
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PRODUCTS = {
    "infiltrator-nsh": "flows.rs",
    "infiltrator-slint": "rules_and_settings_tests.rs",
}
MOUNT = re.compile(r'^\s*#\[\s*path\s*=\s*"([^"]+)"\s*\]', re.MULTILINE)
TEST = re.compile(r"#\[\s*(?:[\w:]+::)?test(?:\s*\(|\s*\])")


def scan(root: Path) -> list[str]:
    problems = []
    for package, entry in PRODUCTS.items():
        crate = (root / "crates" / package).resolve()
        if not (crate / "Cargo.toml").is_file():
            problems.append(f"{package}: missing product")
            continue
        target = crate / "tests" / entry
        if not target.is_file() or not TEST.search(target.read_text(encoding="utf-8")):
            problems.append(f"{target}: missing interaction tests")
        for directory in ("src", "tests"):
            for path in sorted((crate / directory).rglob("*.rs")):
                if path.name == "mod.rs":
                    problems.append(f"{path}: reserved module filename")
                for mount in MOUNT.findall(path.read_text(encoding="utf-8")):
                    mounted = (path.parent / mount).resolve()
                    if not mounted.is_relative_to(crate) or not mounted.is_file():
                        problems.append(f"{path}: unresolved or foreign module {mount}")
    return problems


def self_test() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for package, entry in PRODUCTS.items():
            crate = root / "crates" / package
            (crate / "tests").mkdir(parents=True)
            (crate / "Cargo.toml").touch()
            (crate / "tests" / entry).write_text("#[test] fn click() {}")
        assert not scan(root)
        source = root / "crates/infiltrator-nsh/tests/flows.rs"
        source.write_text('#[path = "../../infiltrator-slint/tests/rules_and_settings_tests.rs"]')
        assert len(scan(root)) == 2  # missing interaction plus foreign path
        source.write_text('#[test] fn probe() {}\n#[path = "absent.rs"]')
        assert len(scan(root)) == 1
        source.with_name("mod.rs").touch()
        assert len(scan(root)) == 2


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=ROOT)
    parser.add_argument("--mode", choices=("report", "enforce"), default="enforce")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        print("Test layout guard self-test: PASS")
        return 0
    violations = scan(args.repo_root)
    print(f"Test layout guard (NSH / Slint): violations={len(violations)}")
    for problem in violations:
        print(f" - {problem}")
    return int(bool(violations) and args.mode == "enforce")


if __name__ == "__main__":
    raise SystemExit(main())
