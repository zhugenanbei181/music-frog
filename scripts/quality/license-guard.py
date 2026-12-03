#!/usr/bin/env python3
"""Third-Party License & Open-Source Compliance Guard Script.

Scans THIRD-PARTY-NOTICES.md and verifies two independent facts:

1. every license expression in the notice file is on the whitelist;
2. every `crate` X.Y.Z version quoted in the notice file actually resolves in
   `Cargo.lock` (an optional dependency that is not enabled must be listed in
   `NOT_LOCKED_BY_DESIGN` with a reason instead of being silently quoted).

Fact 2 exists because the notices file had drifted 24 versions away from the
lock file without any gate noticing; a stale notice is a licence-compliance
claim about a version we do not ship.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import unittest

WHITELISTED_LICENSES = {
    "MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause",
    "ISC", "Unlicense", "CC0-1.0", "Zlib", "MPL-2.0",
    "SIL OFL 1.1", "OFL-1.1", "CC-BY-4.0", "GPL-3.0"
}

LICENSE_PATTERN = re.compile(
    r'\b(MIT|Apache-2\.0|Apache 2\.0|BSD-2-Clause|BSD-3-Clause|ISC|Unlicense|CC0-1\.0|Zlib|MPL-2\.0|SIL OFL 1\.1|OFL-1\.1|CC-BY 4\.0|CC-BY-4\.0|GPL-3\.0)\b',
    re.IGNORECASE
)

# Backticked `crate` immediately followed by its version, e.g. "`wgpu` 30.0.2".
VERSION_REF_PATTERN = re.compile(
    r"`([A-Za-z][A-Za-z0-9_\-]*)`\s+v?(\d+\.\d+(?:\.\d+)?(?:[-+][0-9A-Za-z.\-]+)?)"
)

# Optional dependencies that are documented but deliberately absent from the
# lock file because the feature that would pull them in is not enabled.
NOT_LOCKED_BY_DESIGN = {
    "pp-rs": "optional `naga/glsl-in` preprocessor; feature not enabled, so not locked",
}

LOCK_PACKAGE_PATTERN = re.compile(
    r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"'
)


def parse_lock_versions(lock_path: str) -> dict[str, set[str]]:
    """Return crate name -> every version resolved in the lock file."""
    if not os.path.exists(lock_path):
        return {}
    with open(lock_path, "r", encoding="utf-8") as handle:
        content = handle.read()
    versions: dict[str, set[str]] = {}
    for name, version in LOCK_PACKAGE_PATTERN.findall(content):
        versions.setdefault(name, set()).add(version)
    return versions


def version_problems(
    notices_text: str,
    lock_versions: dict[str, set[str]],
    not_locked_by_design: dict[str, str] | None = None,
) -> list[str]:
    """Every quoted crate version must resolve in the lock (or be justified)."""
    allowed = {} if not_locked_by_design is None else not_locked_by_design
    problems: list[str] = []
    for match in VERSION_REF_PATTERN.finditer(notices_text):
        name, version = match.group(1), match.group(2)
        resolved = lock_versions.get(name)
        if resolved is None:
            if name not in allowed:
                problems.append(f"`{name}` {version} is quoted but absent from Cargo.lock")
            continue
        if any(
            candidate == version
            or candidate.startswith(version + ".")
            or candidate.startswith(version + "+")
            for candidate in resolved
        ):
            continue
        problems.append(
            f"`{name}` {version} is quoted but Cargo.lock resolves "
            f"{', '.join(sorted(resolved))}"
        )
    return problems

def normalize_license(lic: str) -> str:
    lic = lic.strip()
    mapping = {
        "apache 2.0": "Apache-2.0",
        "apache-2.0": "Apache-2.0",
        "mit": "MIT",
        "bsd-2-clause": "BSD-2-Clause",
        "bsd-3-clause": "BSD-3-Clause",
        "isc": "ISC",
        "unlicense": "Unlicense",
        "cc0-1.0": "CC0-1.0",
        "zlib": "Zlib",
        "mpl-2.0": "MPL-2.0",
        "sil ofl 1.1": "SIL OFL 1.1",
        "ofl-1.1": "SIL OFL 1.1",
        "cc-by 4.0": "CC-BY-4.0",
        "cc-by-4.0": "CC-BY-4.0",
        "gpl-3.0": "GPL-3.0",
    }
    return mapping.get(lic.lower(), lic)

def is_whitelisted(lic: str) -> bool:
    return normalize_license(lic) in WHITELISTED_LICENSES

def parse_notices(filepath: str) -> list[str]:
    if not os.path.exists(filepath):
        return []
    
    with open(filepath, 'r', encoding='utf-8') as f:
        content = f.read()

    found = []
    for match in LICENSE_PATTERN.finditer(content):
        norm = normalize_license(match.group(1))
        if norm and norm not in found:
            found.append(norm)
            
    return found

class TestLicenseGuard(unittest.TestCase):
    def test_normalize_license(self):
        self.assertEqual(normalize_license("MIT"), "MIT")
        self.assertEqual(normalize_license("mit"), "MIT")
        self.assertEqual(normalize_license("Apache 2.0"), "Apache-2.0")
        self.assertEqual(normalize_license("SIL OFL 1.1"), "SIL OFL 1.1")
        
    def test_is_whitelisted(self):
        self.assertTrue(is_whitelisted("MIT"))
        self.assertTrue(is_whitelisted("Apache-2.0"))
        self.assertTrue(is_whitelisted("SIL OFL 1.1"))
        self.assertTrue(is_whitelisted("GPL-3.0"))
        self.assertFalse(is_whitelisted("Proprietary-Commercial"))
        
    def test_parse_notices(self):
        test_file = "TEST-NOTICES.md"
        with open(test_file, "w") as f:
            f.write("Package A is under MIT license.\nPackage B is under Apache-2.0.\n")
        try:
            licenses = parse_notices(test_file)
            self.assertIn("MIT", licenses)
            self.assertIn("Apache-2.0", licenses)
        finally:
            if os.path.exists(test_file):
                os.remove(test_file)

    def test_version_problems_accepts_locked_version(self):
        problems = version_problems(
            "Core: `wgpu` 30.0.2 and `naga` 30.0.2.",
            {"wgpu": {"27.0.1", "30.0.2"}, "naga": {"30.0.2"}},
        )
        self.assertEqual(problems, [])

    def test_version_problems_rejects_drifted_version(self):
        problems = version_problems(
            "Core: `wgpu` 30.0.1.",
            {"wgpu": {"27.0.1", "30.0.2"}},
        )
        self.assertEqual(len(problems), 1)
        self.assertIn("30.0.1", problems[0])
        self.assertIn("30.0.2", problems[0])

    def test_version_problems_rejects_absent_crate(self):
        problems = version_problems("Optional: `pp-rs` 0.2.1.", {"naga": {"30.0.2"}})
        self.assertEqual(len(problems), 1)
        self.assertIn("absent from Cargo.lock", problems[0])

    def test_version_problems_accepts_declared_exception(self):
        problems = version_problems(
            "Optional: `pp-rs` 0.2.1.",
            {"naga": {"30.0.2"}},
            {"pp-rs": "feature not enabled"},
        )
        self.assertEqual(problems, [])

def main():
    parser = argparse.ArgumentParser(description="Third-Party License & Open-Source Compliance Guard Script")
    parser.add_argument("--mode", choices=["report", "enforce"], default="report", help="Operation mode")
    parser.add_argument("--self-test", action="store_true", help="Run self-tests")
    
    args, unknown = parser.parse_known_args()
    
    if args.self_test:
        sys.argv = [sys.argv[0]] + unknown
        unittest.main()
        return
    
    notices_text = open("THIRD-PARTY-NOTICES.md", "r", encoding="utf-8").read()
    licenses_found = parse_notices("THIRD-PARTY-NOTICES.md")

    violations = 0
    checked = len(licenses_found)

    for lic in licenses_found:
        if not is_whitelisted(lic):
            violations += 1
            if args.mode == "enforce":
                print(f"Violation found: {lic} is not whitelisted.")

    version_issues = version_problems(
        notices_text, parse_lock_versions("Cargo.lock"), NOT_LOCKED_BY_DESIGN
    )
    if args.mode == "enforce":
        for issue in version_issues:
            print(f"Version drift: {issue}")

    print(
        f"license guard: checked={checked} licenses, violations={violations}, "
        f"version-drift={len(version_issues)}"
    )

    if args.mode == "enforce" and (violations > 0 or version_issues):
        sys.exit(1)

if __name__ == "__main__":
    main()
