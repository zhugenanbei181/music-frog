#!/usr/bin/env python3
"""Verify a pinned 0.80 backend checkout without starting a UI or publishing."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
BASELINE = "ad88600236effc16eef35dad50a502cc9b194a9e"
SUITES = {
    "contract": ("lurker-core-contract", "infiltrator-contract"),
    "application": ("infiltrator-application",),
    "owner": ("infiltrator-composition", "infiltrator-desktop"),
    "cli": ("infiltrator-cli",),
    "driver": ("concord-driver",),
    "ios-host": ("infiltrator-ios",),
}
NATIVE = (
    ("driver-loopback", "concord-driver", "native_loopback", "CONCORD_REAL_BINARY"),
    ("owner-loopback", "infiltrator-desktop", "concord_owner", "CONCORD_TEST_BINARY"),
    ("cli-config", "infiltrator-cli", "concord_cli", "CONCORD_TEST_BINARY"),
)
CARGO_TOOLS = (
    "PATH", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "CARGO_TARGET_DIR",
    "CARGO_PROFILE_DEV_DEBUG", "CARGO_PROFILE_TEST_DEBUG", "CARGO_INCREMENTAL", "CARGO_BUILD_JOBS",
    "CC", "CXX", "PKG_CONFIG_PATH", "LIBRARY_PATH", "LD_LIBRARY_PATH",
)


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def checked_tree(sha: str) -> str:
    if not re.fullmatch(r"[a-f0-9]{40}", sha) or git("rev-parse", "HEAD") != sha:
        raise ValueError("pass the full SHA of the checked-out 0.80 candidate")
    if git("status", "--porcelain=v1", "--untracked-files=normal"):
        raise ValueError("use a clean checkout of the candidate")
    ancestry = subprocess.run(["git", "merge-base", "--is-ancestor", BASELINE, sha],
                              cwd=ROOT, check=False)
    if ancestry.returncode:
        raise ValueError("fetch enough 0.80 history to prove candidate ancestry")
    return git("rev-parse", "HEAD^{tree}")


def isolated_environment(out: Path) -> dict[str, str]:
    env = {key: os.environ[key] for key in CARGO_TOOLS if key in os.environ}
    home = Path.home()
    env.setdefault("PATH", os.defpath)
    env.setdefault("CARGO_HOME", str(home / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(home / ".rustup"))
    for key in ("HOME", "MIHOMO_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME",
                "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "XDG_STATE_HOME", "TMPDIR"):
        directory = out / key.lower()
        directory.mkdir(mode=0o700)
        env[key] = str(directory)
    env.update(CARGO_NET_OFFLINE="true", DBUS_SESSION_BUS_ADDRESS="disabled:",
               DBUS_SYSTEM_BUS_ADDRESS="disabled:", LC_ALL="C.UTF-8", TZ="UTC")
    return env


def require_loopback_only() -> None:
    # The real Concord proof is intentionally a private Linux runner check.
    # No fallback to a user LAN or to an exterior proxy on failure.
    entries = Path("/proc/net/dev").read_text(encoding="utf-8").splitlines()[2:]
    interfaces = {line.split(":", 1)[0].strip() for line in entries if ":" in line}
    if interfaces != {"lo"}:
        raise ValueError("real Concord tests require a dedicated network with only loopback")


def digest(path: Path) -> str:
    with path.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def test_command(packages: tuple[str, ...], jobs: int) -> list[str]:
    argv = ["cargo", "nextest", "run", "--locked", "--offline", "--no-fail-fast",
            "--no-tests", "fail", "--build-jobs", str(jobs), "--test-threads", "4"]
    for package in packages:
        argv.extend(("-p", package))
    return argv


def run_leg(out: Path, name: str, argv: list[str], env: dict[str, str]) -> dict:
    filename = f"{name}.log"
    log = out / filename
    with log.open("wb") as stream:
        try:
            rc = subprocess.run(argv, cwd=ROOT, env=env, stdout=stream,
                                stderr=subprocess.STDOUT, check=False,
                                timeout=5400).returncode
        except OSError as error:
            stream.write((str(error) + "\n").encode())
            rc = 127
        except subprocess.TimeoutExpired:
            stream.write(b"backend leg exceeded 90 minutes\n")
            rc = 124
    print(f"{name}: {'passed' if rc == 0 else 'failed'} ({rc}), {log}", flush=True)
    return {"name": name, "argv": argv, "exit_code": rc, "log": filename, "sha256": digest(log)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--suite", action="append", choices=(*SUITES, "native"),
                        help="repeatable; defaults to all local offline backend suites")
    parser.add_argument("--concord-binary", type=Path,
                        help="explicit official pinned executable; only with --suite native")
    parser.add_argument("--jobs", type=int, choices=(1, 2, 3, 4), default=1)
    args = parser.parse_args()
    chosen = tuple(dict.fromkeys(args.suite or SUITES))
    if ("native" in chosen) != (args.concord_binary is not None):
        parser.error("--suite native and --concord-binary must be supplied together")
    steps = []
    try:
        tree = checked_tree(args.sha)
        binary = args.concord_binary
        if binary is not None:
            require_loopback_only()
            if not binary.is_absolute() or not binary.is_file() or not os.access(binary, os.X_OK):
                raise ValueError("supply an absolute path to an executable pinned Concord asset")
            binary_sha256 = digest(binary)
        else:
            binary_sha256 = None

        begin = datetime.now(timezone.utc)
        out = ROOT / "target/verify-080-backend" / (begin.strftime("%Y%m%dT%H%M%SZ") + f"-{os.getpid()}")
        if not out.resolve().is_relative_to(ROOT):
            raise ValueError("backend output resolves outside the checkout")
        git("check-ignore", str(out.relative_to(ROOT) / "result.json"))
        out.mkdir(parents=True, exist_ok=False)
        env = isolated_environment(out)
        # One Cargo graph for regular suites avoids rebuilding the same
        # dependencies with a different set of features between each suite.
        local_suites = tuple(suite for suite in chosen if suite != "native")
        packages = tuple(dict.fromkeys(name for suite in local_suites for name in SUITES[suite]))
        if packages:
            label = local_suites[0] if len(local_suites) == 1 else "backend-matrix"
            steps.append(run_leg(out, label, test_command(packages, args.jobs), env))
        if "native" in chosen:
            for label, package, binary_test, variable in NATIVE:
                argv = test_command((package,), args.jobs)
                argv.extend(("--test", binary_test, "--run-ignored", "only"))
                steps.append(run_leg(out, label, argv, {**env, variable: str(binary)}))
        checked_tree(args.sha)
        if binary is not None and digest(binary) != binary_sha256:
            raise ValueError("the supplied asset changed during verification")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"backend verification refused: {error}", file=sys.stderr)
        return 2

    passed = all(step["exit_code"] == 0 for step in steps)
    result = {
        "scope": "non-UI development verification, not device or release certification",
        "commit": args.sha,
        "tree": tree,
        "baseline": BASELINE,
        "platform": platform.system(),
        "cargo_lock_sha256": digest(ROOT / "Cargo.lock"),
        "architecture": platform.machine(),
        "started_utc": begin.isoformat(timespec="seconds"),
        "completed_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "suites": list(chosen),
        "concord_binary_sha256": binary_sha256,
        "steps": steps,
        "passed": passed,
    }
    path = out / "result.json"
    path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(path)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
