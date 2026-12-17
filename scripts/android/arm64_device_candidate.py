#!/usr/bin/env python3
"""Local candidate admission for the physical-device collector; never runs APK code or adb."""

import argparse
import importlib.util
from pathlib import Path
import re
import subprocess
import sys
from zipfile import BadZipFile, ZipFile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--flavor", required=True)
    parser.add_argument("--sdk", type=Path, required=True)
    args = parser.parse_args()
    # Reuse the package verifier's bounded native-ZIP, ELF and SDK pin checks.
    # That verifier's full pipeline is Debug-only; this gate also admits Release.
    spec = importlib.util.spec_from_file_location("verify_debug_apks", Path(__file__).with_name("verify-debug-apks.py"))
    assert spec is not None and spec.loader is not None
    verifier = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(verifier)
    guard = verifier.load_module("product_guard", "scripts/quality/android-product-identity-guard.py")
    try:
        identity = guard.read_properties()
        build_tools = args.sdk / "build-tools" / verifier.read_pins()["android.build.tools"]
        aapt = build_tools / "aapt"
        problems = guard.apk_problems(args.flavor, args.apk, aapt, identity)
        if problems:
            raise ValueError("; ".join(problems))
        launcher = verifier.prefixed(identity[f"{args.flavor}.launcher_activity"], identity["android.namespace"])
        badging = verifier.execute(aapt, "dump", "badging", args.apk)
        if re.findall(r"^launchable-activity: name='([^']+)'", badging, re.MULTILINE) != [launcher]:
            raise ValueError(f"{args.flavor}: expected the registered packaged launcher {launcher}")
        verifier.execute(build_tools / "apksigner", "verify", args.apk)
        with ZipFile(args.apk) as archive:
            # ARM64 splits and the two-ABI universal are valid. Reject foreign,
            # duplicate, missing, mislabeled or extra native objects.
            abis = {"arm64-v8a"}
            if any(n.startswith("lib/x86_64/") for n in archive.namelist()):
                abis.add("x86_64")
            for abi, members in verifier.archive_native(archive, abis).items():
                for name in members.values():
                    facts = verifier.elf_facts(archive.read(name), abi)
                    print(f"{name}: ELF64 ET_DYN e_machine={facts['machine']}")
        print(f"package={identity[f'{args.flavor}.application_id']} launcher={launcher}")
    except (BadZipFile, KeyError, OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"Candidate rejected: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
