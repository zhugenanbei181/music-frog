#!/usr/bin/env python3
"""Enforce release triggers and the narrow dev-only acceptance exception."""

from __future__ import annotations

from pathlib import Path
import hashlib
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "quality"))
from structure_gate_ownership import (  # noqa: E402  (path bootstrap above)
    NO_COMPILE_GATE_ENV,
    NO_COMPILE_GATE_TRUTHY,
    RUSTDOC_DOCS,
    SKIP_EXIT_CODE,
)
# Pin the entire one-shot diagnostic, including triggers, privileges and output.
DEV_REPEAT = "dev-repeat.yml"
DEV_REPEAT_SHA256 = "4e48e93064144d4acbbd1148dbc34ff8d7462682091574f4c1920cd5aacb89bb"
DEV_GATE = "dev-acceptance.yml"
DEV_CAPTURE = "dev-capture.yml"
DEV_CONDITION = "    if: github.event_name == 'push' && github.ref == 'refs/heads/dev'"
DEV_HEADER = """name: dev acceptance 0.80
on:
  push:
    branches: [dev]
    paths: [.github/workflows/dev-acceptance.yml]

permissions:
  contents: read

concurrency:
  group: dev-acceptance-080
  cancel-in-progress: true

jobs:"""
DEV_RUNNERS = {"windows": "windows-latest", "android": "ubuntu-26.04", "structure": "ubuntu-26.04"}


def dev_acceptance_problems(text: str, filename: str = DEV_GATE) -> list[str]:
    """Only the reviewed dev-only path exception may allocate these runners."""
    problems = []
    prefix = f".github/workflows/{filename}"
    capture = filename == DEV_CAPTURE
    header = DEV_HEADER.replace("acceptance", "capture").replace("0.80", "0.71").replace("-080", "-071") if capture else DEV_HEADER
    runners = {"capture": "ubuntu-26.04"} if capture else DEV_RUNNERS
    if not text.startswith(header + "\n"):
        return [f"{prefix}: expected exact dev push, self path, read-only permissions and concurrency"]
    body = text[len(header):]
    if any(line.strip() and not line.startswith("  ") for line in body.splitlines()):
        problems.append(f"{prefix}: unexpected extra top-level configuration")
    jobs = job_blocks(text)
    keys = [line for line in body.splitlines() if re.match(r"^  \S", line)]
    if sorted(keys) != sorted(f"  {key}:" for key in runners):
        problems.append(f"{prefix}: expected jobs {sorted(runners)}")
    if re.search(r"(?im)^\s*(?:permissions|environment|container|services|secrets):"
                 r"|\bsecrets\b|github\.token|\bGITHUB_TOKEN\b|cargo\s+publish|gh\s+release"
                 r"|upload-artifact|git\s+push|\./\.github/workflows/", body):
        problems.append(f"{prefix}: credentials, uploads, release steps or additional privileges")
    for name, runner in runners.items():
        lines = jobs.get(name, [])
        job = f"{prefix}: {name}"
        if [s for s in lines if s.startswith("    if:")] != [DEV_CONDITION]:
            problems.append(f"{job} must check event and exact dev ref before allocating a runner")
        if [s for s in lines if s.startswith("    runs-on:")] != [f"    runs-on: {runner}"]:
            problems.append(f"{job} must run on {runner}")
        limits = [s for s in lines if s.startswith("    timeout-minutes:")]
        if len(limits) != 1 or not re.fullmatch(r"    timeout-minutes: (?:[1-9]|[1-9]\d|1[0-7]\d|180)", limits[0]):
            problems.append(f"{job} must have a timeout no longer than 180 minutes")
        joined = "\n".join(lines)
        if name == "structure":
            for required in ("cargo build --locked -p infiltrator-contract --bin export_page_structure",
                             'sudo unshare --net -- /usr/sbin/runuser -u "$(id -un)" -- env -i HOME="$HOME" PATH="$PATH" CARGO_NET_OFFLINE=true cargo nextest run --locked -p infiltrator-contract --lib --build-jobs 4 --test-threads 4 --no-fail-fast',
                             "python3 scripts/parity/space_utilization.py --check-export"):
                if "        run: " + required not in lines:
                    problems.append(f"{job} missing contract freshness check: {required}")
            if "        run: cargo fmt --all --check" not in lines:
                problems.append(f"{job} requires main formatting gate")
            if "run: bash scripts/quality/check-structure.sh" not in joined or "fetch-depth: 0" not in joined:
                problems.append(f"{job} requires a complete history and the structure gate")
            if "run: python3 scripts/quality/android-product-identity-guard.py --release-tag v0.80.0" not in joined:
                problems.append(f"{job} must check the candidate product version")
        if name == "windows":
            if "    strategy:\n      max-parallel: 2\n      fail-fast: false\n      matrix:\n" not in joined:
                problems.append(f"{job} must bound parallel builds")
        elif name == "capture":
            if "    strategy:" in joined or joined.count("for SURFACE in slint iced bevy; do") != 1:
                problems.append(f"{job} requires one runner with all desktop surfaces in sequence")
            for required in ('python3 scripts/parity/trial_viewport_coverage.py || {', 'coverage=$?',
                             'verify_batch default', 'verify_batch grid', 'verify_batch compact-list',
                             'INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared', 'stage_proxy_layout_matrix.py --shared',
                             'exit "$coverage"', "sudo unshare --net --", "CARGO_NET_OFFLINE=true LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=vulkan",
                             'INFILTRATOR_CAPTURE_MATRIX="$matrix"', 'INFILTRATOR_CAPTURE_OUT_DIR="$out"', 'out="$stage/out"',
                             'out="$PWD/.evidence/corpora/$SURFACE"',
                             'matrix="$PWD/scripts/capture_${SURFACE}_scenarios.tsv"',
                             'python3 scripts/parity/stage_viewport_matrix.py "$batch/candidate"',
                             'cmp -s "$input" "$batch/candidate/$input"',
                             'git diff --exit-code --quiet HEAD -- scripts/capture_*_scenarios.tsv scripts/parity/screenshot_aliases.tsv',
                             'git rev-parse HEAD >.evidence/captures/formal.begin',
                             'CARGO_NET_OFFLINE=true python3 -B scripts/quality/verify_formal_capture.py "$batch" || audit=$?',
                             'if (( audit > 1 )); then', 'if (( audit != 0 )); then failed=1; fi',
                             'enforce receipt-freshness-guard', 'enforce screenshot-identity-guard',
                             'enforce capture-corpus-integrity-guard',
                             'enforce slint-dock-material-guard --captures-dir "$(cat "$batch/slint/formal-run")"',
                             'python3 -B "scripts/quality/$1.py" --mode enforce',
                             'cargo clean --offline --target-dir "$cache"',
                             'exit "$failed"', 'if (( result != 0 )); then',
                             'dbus-run-session -- bash "scripts/capture-$SURFACE-matrix.sh"',
                             'python3 scripts/parity/space_utilization.py --surface "$SURFACE" --run "$run" --enforce || {', 'coverage=1'):
                if required not in joined:
                    problems.append(f"{job} missing isolated capture check: {required}")
            if "ci-free-disk" in joined or re.search(r"(?i)upload|actions/cache|gh\s+api|printenv", joined):
                problems.append(f"{job} must not clear host tools, upload, cache or export data")
        elif "    strategy:" in lines:
            problems.append(f"{job} must not expand into a matrix")
        if joined.count("actions/checkout@") != 1 or not re.search(
            r"actions/checkout@[^\s]+\n        with:\n          persist-credentials: false(?:\n|$)", joined
        ):
            problems.append(f"{job} must check out once without persisting credentials")
    return problems


EXPECTED_EVENTS = {
    "verify-071-slice.yml": {"push"},
    "verify-maintenance-platform.yml": {"push"},
    DEV_GATE: {"push"},
    DEV_CAPTURE: {"push"},
    DEV_REPEAT: {"push"},
    "android-device.yml": {"workflow_dispatch"},
    "android.yml": {"workflow_dispatch"},
    "nsh.yml": {"workflow_dispatch"},
    "parity.yml": {"workflow_dispatch"},
    "release.yml": {"push"},
    # The ecosystem gate compiles the neutral gallery and runs the
    # type-checked SemVer analysis plus the headless chaos matrix. It
    # is expensive, so only a controlled `v*` tag starts a job.
    "ecosystem-gate.yml": {"workflow_dispatch"},
    "release-neutral-crates.yml": {"push", "workflow_dispatch"},
    "test.yml": {"workflow_call"},
    "main-gate.yml": {"push"},
}
TAG_JOB_CONDITION = "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')"

# The neutral crates.io release workflow publishes the seven neutral crates.
# A manual dispatch is a dry-run rehearsal, so its jobs may also start from
# `workflow_dispatch`; the publish job must never do so.
NEUTRAL_RELEASE_WORKFLOW = "release-neutral-crates.yml"
NEUTRAL_RELEASE_JOB_CONDITION = (
    "    if: github.event_name == 'workflow_dispatch' || "
    "(github.ref_type == 'tag' && startsWith(github.ref_name, 'v'))"
)
NEUTRAL_RELEASE_PUBLISH_CONDITION = (
    "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v') "
    "&& github.event_name == 'push'"
)

# The original no-compile regex stays byte-for-byte and still scans the whole
# workflow text. `doc` is added separately: the phrase `cargo doc` in a comment
# describes the guard's skipped build half, so only non-comment lines can
# commit the workflow to actually building docs.
NO_COMPILE_FORBIDDEN_CARGO = re.compile(
    r"cargo\s+(?:build|check|clippy|nextest|test|run|zigbuild)\b"
)
NO_COMPILE_FORBIDDEN_CARGO_DOC = re.compile(r"cargo\s+doc\b")
NO_COMPILE_ENV_DECLARATION = re.compile(
    rf'(?m)^\s*{re.escape(NO_COMPILE_GATE_ENV)}:\s*[\'"]?(?P<value>[^\s\'#"]+)[\'"]?\s*(?:#.*)?$'
)
STRUCTURE_GATE_SCRIPT = ROOT / "scripts/quality/check-structure.sh"

# A checkout step's `uses:` line (with or without an inline `- `), and the
# `fetch-depth:` inside the `with:` block that follows it.
CHECKOUT_STEP = re.compile(r"^\s*(?:-\s+)?uses:\s*actions/checkout\b")
FETCH_DEPTH = re.compile(r"^\s*fetch-depth:\s*(?P<value>\S+)\s*(?:#.*)?$")

# Commands that ask a *history* question: "is this recorded commit in our
# history", "is the packaging commit an ancestor of HEAD", "does the baseline
# commit still carry this public API". actions/checkout defaults to
# `fetch-depth: 1`, where every one of them answers "not a commit in this
# repository" - so the leg reports a defect that only exists in the shallow
# checkout, and the tree is green locally and red in CI.
HISTORY_DEPENDENT_COMMANDS = (
    "scripts/quality/check-structure.sh",
    "scripts/test.sh",
    "scripts/test-nsh.sh",
    "scripts/parity/evidence_package.py",
    "scripts/quality/semver-compat-guard.py --mode tool",
)


def no_compilation_gate_problems(text: str, gate_text: str | None = None) -> list[str]:
    """The typed contract between the no-compilation workflow and its docs leg.

    The workflow declares exactly one truthful env value; the leg stays
    registered in the structure gate so a compile-capable tree still builds.
    `gate_text` is injectable so planted defects can be tested without editing
    the real gate script.
    """
    prefix = ".github/workflows/main-gate.yml"
    problems: list[str] = []
    if NO_COMPILE_FORBIDDEN_CARGO.search(text):
        problems.append(f"{prefix} must not compile or run tests")
    commands = [line for line in text.splitlines()
                if line.strip() and not line.strip().startswith("#")]
    if any(NO_COMPILE_FORBIDDEN_CARGO_DOC.search(line) for line in commands):
        problems.append(f"{prefix} must not compile or run tests")
    declarations = NO_COMPILE_ENV_DECLARATION.findall(text)
    if len(declarations) != 1:
        problems.append(
            f"{prefix} must declare {NO_COMPILE_GATE_ENV} exactly once (its "
            "rustdoc --mode docs leg needs to know this tree cannot compile)"
        )
    elif declarations[0] not in NO_COMPILE_GATE_TRUTHY:
        problems.append(
            f"{prefix} must set {NO_COMPILE_GATE_ENV} to a truthful value "
            f"(one of {sorted(NO_COMPILE_GATE_TRUTHY)})"
        )
    if gate_text is None:
        if not STRUCTURE_GATE_SCRIPT.is_file():
            problems.append(
                f"{prefix}: the structure gate script is missing, so the "
                "rustdoc --mode docs leg cannot run anywhere"
            )
            return problems
        gate_text = STRUCTURE_GATE_SCRIPT.read_text(encoding="utf-8")
    if RUSTDOC_DOCS not in gate_text:
        problems.append(
            f"{prefix}: the rustdoc --mode docs leg must remain registered in "
            "check-structure.sh so the build really runs in a compile-capable tree"
        )
    return problems


def top_level_events(text: str) -> set[str]:
    lines = text.splitlines()
    try:
        on_index = next(index for index, line in enumerate(lines) if line == "on:")
    except StopIteration:
        return set()

    events: set[str] = set()
    for line in lines[on_index + 1 :]:
        if line and not line[0].isspace() and not line.lstrip().startswith("#"):
            break
        match = re.match(r"^  ([A-Za-z][A-Za-z0-9_-]*):\s*(?:#.*)?$", line)
        if match:
            events.add(match.group(1))
    return events


def job_blocks(text: str) -> dict[str, list[str]]:
    """Return top-level job blocks without depending on a YAML package."""
    lines = text.splitlines()
    try:
        jobs_index = next(index for index, line in enumerate(lines) if line == "jobs:")
    except StopIteration:
        return {}

    jobs: dict[str, list[str]] = {}
    active_job: str | None = None
    for line in lines[jobs_index + 1 :]:
        if line and not line[0].isspace() and not line.lstrip().startswith("#"):
            break
        match = re.match(r"^  ([A-Za-z][A-Za-z0-9_-]*):\s*(?:#.*)?$", line)
        if match:
            active_job = match.group(1)
            jobs[active_job] = []
        elif active_job is not None:
            jobs[active_job].append(line)
    return jobs


def shallow_checkout_problems(text: str, filename: str) -> list[str]:
    """Every job that asks a history question must fetch the full history.

    A job may check the repository out several times, so the rule is per
    checkout step: the step either says nothing (the action's own default is
    `fetch-depth: 1`) or names a depth that still truncates the commits the
    guard needs. Only `fetch-depth: 0` is a real history. Comment lines are
    stripped first, so a workflow that merely *names* a history command in
    prose is not forced to fetch one.
    """
    problems: list[str] = []
    for job_name, lines in job_blocks(text).items():
        code = [line for line in lines if not line.lstrip().startswith("#")]
        joined = "\n".join(code)
        needed = next((command for command in HISTORY_DEPENDENT_COMMANDS if command in joined), None)
        if needed is None:
            continue
        for index, line in enumerate(code):
            if not CHECKOUT_STEP.match(line):
                continue
            depth = ""
            for following in code[index + 1 : index + 25]:
                if re.match(r"^\s*-\s", following):
                    break
                found = FETCH_DEPTH.match(following)
                if found:
                    depth = found.group("value").strip("'\"")
                    break
            if depth == "0":
                continue
            stated = f"declares fetch-depth {depth!r}" if depth else "keeps the shallow fetch-depth: 1 default"
            problems.append(
                f".github/workflows/{filename} job '{job_name}' runs {needed}, "
                f"which needs git history, but its checkout step {stated}"
            )
    return problems


def neutral_release_problems(text: str) -> list[str]:
    """Policy of the neutral crates.io release workflow.

    The workflow may only start automatically for a `v*` tag, a manual
    dispatch is a dry-run rehearsal, and the upload itself must be gated on
    the crates.io API token stored in the repository secret
    `CARGO_REGISTRY_TOKEN`.
    """
    problems: list[str] = []
    prefix = f".github/workflows/{NEUTRAL_RELEASE_WORKFLOW}"

    match = re.search(
        r"(?ms)^  push:\s*\n(?P<body>(?:^    .*\n|^      .*\n|^        .*\n)*)", text
    )
    if not match:
        problems.append(f"{prefix} must declare a tag-only push trigger")
    else:
        push_body = match.group("body")
        if "tags:" not in push_body or '"v*"' not in push_body or "branches:" in push_body:
            problems.append(f"{prefix} push trigger must match v* tags only")

    jobs = job_blocks(text)
    if not jobs:
        problems.append(f"{prefix} must declare at least one job")
    for job_name, lines in jobs.items():
        if (
            NEUTRAL_RELEASE_JOB_CONDITION in lines
            or NEUTRAL_RELEASE_PUBLISH_CONDITION in lines
        ):
            continue
        problems.append(
            f"{prefix} job '{job_name}' must skip non-v* refs before assigning a runner"
        )

    publish_jobs = [
        job_name
        for job_name, lines in jobs.items()
        if NEUTRAL_RELEASE_PUBLISH_CONDITION in lines
    ]
    if not publish_jobs:
        problems.append(f"{prefix} must gate its publish job on a v* tag push")
    for job_name in publish_jobs:
        body = "\n".join(jobs[job_name])
        if "secrets.CARGO_REGISTRY_TOKEN" not in body:
            problems.append(
                f"{prefix} job '{job_name}' must read the crates.io token from "
                "secrets.CARGO_REGISTRY_TOKEN"
            )
        if "exit 1" not in body:
            problems.append(
                f"{prefix} job '{job_name}' must fail loudly when the crates.io "
                "token secret is missing"
            )

    commands = [
        line.strip()
        for line in text.splitlines()
        if line.strip() and not line.strip().startswith("#")
    ]
    for command in commands:
        if re.search(r"(?:^|[\s;&|])cargo\s+publish\b", command):
            problems.append(
                f"{prefix} must publish through scripts/quality/neutral-release-guard.py, "
                "not through a raw cargo publish"
            )
            break
    if any(re.search(r"--token\b", command) for command in commands):
        problems.append(
            f"{prefix} must not pass a crates.io token on the command line"
        )
    return problems


def source_problems(root: Path = ROOT) -> list[str]:
    workflow_dir = root / ".github/workflows"
    if not workflow_dir.is_dir():
        return [f"GitHub workflow directory is missing: {workflow_dir}"]

    actual_files = {path.name for path in workflow_dir.glob("*.y*ml")}
    problems: list[str] = []
    for missing in sorted(set(EXPECTED_EVENTS) - actual_files):
        problems.append(f"registered workflow is missing: .github/workflows/{missing}")
    for unregistered in sorted(actual_files - set(EXPECTED_EVENTS)):
        problems.append(f"workflow trigger policy is not registered: .github/workflows/{unregistered}")

    for filename, expected in EXPECTED_EVENTS.items():
        path = workflow_dir / filename
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        events = top_level_events(text)
        if events != expected:
            problems.append(
                f".github/workflows/{filename} events are {sorted(events)}, expected {sorted(expected)}"
            )
        if filename == "verify-071-slice.yml":
            if hashlib.sha256(path.read_bytes()).hexdigest() != "59a6cf443ec23783981ed50da848cef89186f780ad54c4398388d1138bad2f2d":
                problems.append("Unexpected maintenance control")
            continue
        if filename == "verify-maintenance-platform.yml":
            if hashlib.sha256(path.read_bytes()).hexdigest() != "4049e1196ac044a91a42978607a6d1ca4c47b88444ebd8de83067fef821e4a9a":
                problems.append("Unexpected pinned maintenance platform control")
            continue
        if filename == DEV_REPEAT:
            if hashlib.sha256(path.read_bytes()).hexdigest() != DEV_REPEAT_SHA256:
                problems.append("dev-repeat.yml differs from the reviewed read-only synthetic diagnostic")
            continue
        if filename in (DEV_GATE, DEV_CAPTURE):
            problems.extend(dev_acceptance_problems(text, filename))
            continue
        if filename == "main-gate.yml":
            if not re.search(r"(?m)^  push:\s*\n    branches:\s*\[main\]", text):
                problems.append(
                    ".github/workflows/main-gate.yml must trigger on push to main only"
                )
            gate_script = root / "scripts/quality/check-structure.sh"
            gate_text = (gate_script.read_text(encoding="utf-8")
                         if gate_script.is_file() else "")
            problems.extend(no_compilation_gate_problems(text, gate_text))
            continue
        if filename == NEUTRAL_RELEASE_WORKFLOW:
            problems.extend(neutral_release_problems(text))
            continue
        if filename == "release.yml":
            if not re.search(r'(?ms)^  push:\s*\n(?P<body>(?:^    .*\n|^      .*\n|^        .*\n)*)', text):
                problems.append(".github/workflows/release.yml must declare a tag-only push trigger")
            else:
                push_body = re.search(
                    r'(?ms)^  push:\s*\n(?P<body>(?:^    .*\n|^      .*\n|^        .*\n)*)', text
                ).group("body")
                if "tags:" not in push_body or '"v*"' not in push_body or "branches:" in push_body:
                    problems.append(".github/workflows/release.yml push trigger must match v* tags only")
            jobs = job_blocks(text)
            preflight = jobs.get("validate-release-ref", [])
            test_gate = jobs.get("test-gate", [])
            if not preflight or not any(
                "android-product-identity-guard.py --release-tag \"$GITHUB_REF_NAME\"" in line
                for line in preflight
            ):
                problems.append(
                    ".github/workflows/release.yml must validate the exact product version tag before tests"
                )
            if not any("needs: [validate-release-ref]" in line for line in test_gate):
                problems.append(
                    ".github/workflows/release.yml test-gate must wait for release tag validation"
                )
            for build_job in ("build-desktop", "build-android"):
                if not any("needs: [test-gate]" in line for line in jobs.get(build_job, [])):
                    problems.append(
                        f".github/workflows/release.yml {build_job} must wait for the validated test gate"
                    )
        else:
            jobs = job_blocks(text)
            if not jobs:
                problems.append(f".github/workflows/{filename} must declare at least one job")
            for job_name, lines in jobs.items():
                if TAG_JOB_CONDITION not in lines:
                    problems.append(
                        f".github/workflows/{filename} job '{job_name}' must skip non-v* refs "
                        "before assigning a runner"
                    )

    test_callers = [
        path.name
        for path in workflow_dir.glob("*.y*ml")
        if "uses: ./.github/workflows/test.yml" in path.read_text(encoding="utf-8")
    ]
    if test_callers != ["release.yml"]:
        problems.append(
            f"test workflow must only be called by release.yml; found {sorted(test_callers)}"
        )

    for filename in sorted(actual_files):
        path = workflow_dir / filename
        problems.extend(
            shallow_checkout_problems(path.read_text(encoding="utf-8"), filename)
        )
    return problems


def main() -> int:
    problems = source_problems()
    if problems:
        print("CI trigger guard: FAILED", file=sys.stderr)
        for problem in problems:
            print(f"- {problem}", file=sys.stderr)
        return 1
    print("CI trigger guard: release triggers and dev acceptance isolation verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
