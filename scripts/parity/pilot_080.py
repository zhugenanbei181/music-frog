#!/usr/bin/env python3
"""Run the 0.80 pilot from a pinned development commit without publishing."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BASELINE = "86ba778e54db22954cb8975a368e23f86bb52220"
FEATURES = (
    "lifecycle-recovery-panel",
    "settings-tun-permission",
    "dns-query-details",
    "rules-provider-refresh-error",
    "profiles-import-modal",
    "profiles-subscription-error",
    "profiles-aggregator-preview",
    "logs-scroll-lock",
    "shell-routing-intent-control",
    "shell-routing-intent-authentication",
)
SURFACES = ("nsh", "slint")


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def checked_tree(sha: str) -> str:
    """Accept detached checkouts too, but not an alias, dirty tree or other history."""
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise ValueError("pass a full, lower-case 0.80 commit SHA, not a ref or abbreviation")
    if git("rev-parse", "HEAD") != sha:
        raise ValueError("HEAD does not match the pinned SHA")
    if git("status", "--porcelain=v1", "--untracked-files=normal"):
        raise ValueError("the checkout is not clean; use a fresh checkout of the pinned SHA")
    ancestry = subprocess.run(
        ["git", "merge-base", "--is-ancestor", BASELINE, sha],
        cwd=ROOT,
        check=False,
    )
    if ancestry.returncode:
        raise ValueError("candidate is not proven to descend from the 0.80 baseline; fetch its history")
    return git("rev-parse", "HEAD^{tree}")


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def registry_rows() -> list[dict[str, str]]:
    """Read the shared registry; presence of an anchor is not a test verdict."""
    registry = ROOT / "scripts/parity/feature_evidence.tsv"
    cells = {}
    with registry.open(encoding="utf-8", newline="") as handle:
        for row in csv.DictReader(handle, delimiter="\t"):
            if row["feature_id"] not in FEATURES or row["level"] != "scenario":
                continue
            key = row["feature_id"], row["surface"]
            if key in cells:
                raise ValueError(f"duplicate scenario declaration: {key}")
            cells[key] = row
    return [cells[feature, surface] for feature in FEATURES for surface in SURFACES]


def commands(mode: str) -> list[tuple[str, list[str]]]:
    if mode == "inspect":
        return []
    if mode == "certify":
        # This is the same authority as the full certification gate, narrowed
        # to the pilot IDs. Missing native capture is a failure, not a skip.
        return [("pilot-certification", [
            "bash", "scripts/parity/accept-surface-interactions.sh", ",".join(FEATURES),
            "--surfaces", ",".join(SURFACES), "--out", "certification",
        ])]
    return [
        ("formatting", ["cargo", "fmt", "--all", "--", "--check"]),
        ("registry", [sys.executable, "-B", "scripts/quality/parity-coverage-guard.py", "--mode", "enforce"]),
        ("no-release-triggers", [sys.executable, "-B", "scripts/quality/ci-trigger-guard.py"]),
        ("nsh-headless", [
            "cargo", "nextest", "run", "--locked", "-p", "infiltrator-nsh",
            "--no-default-features", "--no-fail-fast", "--build-jobs", "1", "--test-threads", "4",
        ]),
    ]


def run_step(out: Path, step: str, argv: list[str]) -> dict:
    if step == "pilot-certification":
        argv = [*argv[:-1], str(out / argv[-1])]
    name = f"{step}.log"
    log = out / name
    with log.open("wb") as stream:
        try:
            code = subprocess.run(
                argv, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT,
                check=False, timeout=7200,
            ).returncode
        except OSError as error:
            stream.write(f"{error}\n".encode())
            code = 127
        except subprocess.TimeoutExpired:
            stream.write(b"\npilot command exceeded two hours\n")
            code = 124
    print(f"{step}: {'passed' if code == 0 else 'failed'} ({code}), {log}", flush=True)
    with log.open("rb") as stream:
        log_sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
    return {
        "name": step,
        "argv": argv,
        "exit_code": code,
        "log": name,
        "log_sha256": log_sha256,
    }


def certificate_covers_pilot(out: Path) -> bool:
    """A successful command still must account for both viewports on both peers."""
    report_path = out / "certification/certification.json"
    try:
        with report_path.open(encoding="utf-8") as handle:
            cells = json.load(handle)["cells"]
        found = {(cell["feature_id"], cell["surface"], cell["viewport"]): cell["status"]
                 for cell in cells}
    except (KeyError, OSError, ValueError):
        return False
    expected = {(feature, surface, viewport)
                for feature in FEATURES for surface in SURFACES
                for viewport in ("standard", "compact")}
    return len(cells) == len(expected) and set(found) == expected and all(
        verdict == "certified" for verdict in found.values()
    )


def create_output() -> Path:
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out = ROOT / "target/verify-080-pilot" / f"{stamp}-{os.getpid()}"
    # The verification job may only write ignored artifacts beneath target.
    if not out.resolve().is_relative_to(ROOT.resolve()):
        raise ValueError("the pilot output directory resolves outside this checkout")
    git("check-ignore", str(out.relative_to(ROOT)) + "/result.json")
    out.mkdir(parents=True, exist_ok=False)
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True, help="full candidate commit SHA")
    parser.add_argument("--mode", choices=("inspect", "headless", "certify"), default="headless")
    args = parser.parse_args()
    try:
        tree = checked_tree(args.sha)
        rows = registry_rows()
        out = create_output()
        started = utc_now()
        steps = [run_step(out, name, argv) for name, argv in commands(args.mode)]
        checked_tree(args.sha)
    except (KeyError, OSError, subprocess.CalledProcessError, ValueError) as error:
        print(f"0.80 pilot: refused: {error}", file=sys.stderr)
        return 2

    coverage = certificate_covers_pilot(out) if args.mode == "certify" else None
    passed = all(step["exit_code"] == 0 for step in steps) and coverage is not False
    report = {
        "mode": args.mode,
        "commit": args.sha,
        "tree": tree,
        "baseline": BASELINE,
        "platform": platform.system(),
        "architecture": platform.machine(),
        "started_utc": started,
        "completed_utc": utc_now(),
        "scenario_declarations": rows,
        "all_pilot_cells_certified": coverage,
        "steps": steps,
        "verdict": (
            "inspection-only" if not steps else
            "incomplete-or-failed" if not passed else
            "pilot-headless-passed" if args.mode == "headless" else
            "pilot-certification-only"
        ),
    }
    location = out / "result.json"
    location.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{report['verdict']}: {location}")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
