#!/usr/bin/env python3
"""Keep the release signing material alive for the build that signs with it.

The Android release leg resolves the signing material into a keystore file, and
the release variant refuses to build without it - that is the intended
fail-closed behaviour, not something to work around. The runner also has to be
scrubbed of that material afterwards.

Both requirements are easy to satisfy in the wrong order. A cleanup step that
runs *before* the build deletes the very file the build requires, and the leg
then fails with "Release artifacts require the persistent release keystore"
while the material was present a moment earlier. The failure looks like a
missing secret, so it is easy to misattribute to the user's secrets instead of
to the step order.

This guard therefore pins the order of the three steps - resolve, build,
remove - and requires the removal to still happen when the build fails.

It also pins the two halves of the signing *identity*, because ordering alone
was not enough: the job once carried a branch that ran `keytool -genkeypair`
with a password committed to the repository whenever the four secrets were
absent, so a public release was signed by a key nobody held and every run
produced a different certificate. Now:

  * the job must fail when a secret is missing, never invent a key;
  * no password may appear literally in the workflow;
  * the built APKs must be verified against `release/signing-identity.json`
    before any artifact is uploaded.
"""

from __future__ import annotations

import argparse
import subprocess
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = Path(".github/workflows/release.yml")

# The repository is public, so a tracked keystore is a leaked product identity,
# and an identity that cannot be rotated without breaking every installed user's
# upgrade path. These are the only file shapes that may hold key material.
# `.password` belongs in this list and not only in `.gitignore`: the bootstrap
# script writes the credential beside the keystore, `.gitignore` is not a
# boundary (`git add -f` defeats it), and this guard is the boundary.
KEY_MATERIAL_SUFFIXES = (
    ".jks",
    ".keystore",
    ".p12",
    ".pk8",
    ".pfx",
    ".password",
    ".passfile",
    ".secret",
)

# The one directory a generated keystore may be placed in locally, and which is
# ignored outright so `git add -A` cannot pick it up.
KEY_DIRECTORY = "secrets/"

# Each entry is (what the rule protects, a path that must be ignored). Probing a
# concrete candidate path rather than the pattern text is what proves the rule is
# live: `.gitignore` semantics differ between `secrets/` and `*.jks`, and a
# pattern that quietly stopped matching would otherwise read as satisfied.
KEY_IGNORE_PROBES = (
    ("a keystore inside `secrets/`", KEY_DIRECTORY + "probe.jks"),
    *(
        (f"a `*{suffix}` file outside that directory", f"probe{suffix}")
        for suffix in KEY_MATERIAL_SUFFIXES
    ),
)

RESOLVE_STEP = "Resolve the release signing material"
BUILD_STEP = "Build all Android release flavors"
REMOVE_STEP = "Remove the release keystore"
GATE_STEP = "Require the release signing secrets"
IDENTITY_STEP = "Verify the release signing identity"

# A key generated inside CI is not a release identity: it cannot be pinned by a
# user, reproduced by the next release, or upgraded against. Any `keytool` key
# generation in the release workflow is therefore forbidden outright, and with
# it the repository-visible password that only ever existed to feed it.
KEY_GENERATION = re.compile(r"keytool\b[^\n]*-genkey")
# The fallback branch passed its password twice on one line, as two separate
# quoted literals: `-storepass "musicfrog-release-ci" \`. Anchoring the pattern
# to the end of the line would miss it, because the trailing ` \` follows the
# literal, so the flag and its quoted value are matched anywhere in the line.
LITERAL_PASSWORD_FLAG = re.compile(
    r"(?:-storepass|-keypass|--ks-pass|--key-pass)[ \t]+[\"'][^\"'$][^\"']*[\"']"
)
# The `NAME: "value"` binding form. `${{ secrets.X }}` and `"${VAR}"` are
# references and stay legal: only a literal is the defect.
LITERAL_PASSWORD_BINDING = re.compile(
    r"(?:RELEASE_KEYSTORE_PASSWORD|RELEASE_KEY_PASSWORD|RELEASE_KEY_ALIAS)"
    r"[ \t]*:[ \t]*[\"'][^\"'$][^\"']*[\"']"
)

STEP_NAME = re.compile(r"^\s*-\s*name:\s*(?P<name>[^#]+?)\s*$")
STEP_IF = re.compile(r"^\s*if:\s*(?P<condition>.+?)\s*$")


def step_order(text: str) -> list[tuple[str, str]]:
    """Every step in the workflow as `(name, if-condition)` in file order."""
    steps: list[tuple[str, str]] = []
    current: str | None = None
    for line in text.splitlines():
        match = STEP_NAME.match(line)
        if match:
            current = match.group("name").strip().strip("'\"")
            steps.append((current, ""))
            continue
        condition = STEP_IF.match(line)
        if condition and steps:
            name, _ = steps[-1]
            steps[-1] = (name, condition.group("condition").strip())
    return steps


def steps_by_job(text: str) -> dict[str, list[tuple[str, str]]]:
    """`(name, if-condition)` per top-level job, in file order.

    Ordering is only meaningful inside one job. Reading the whole file, which an
    earlier version of this guard did, lets a step belonging to a different job
    decide the verdict: `Upload Desktop Artifacts` legitimately precedes every
    Android step, so a "identity check must run before the uploads" rule applied
    file-wide is simply wrong.
    """
    jobs: dict[str, list[tuple[str, str]]] = {}
    current: str | None = None
    for line in text.splitlines():
        job = re.match(r"^  ([A-Za-z][A-Za-z0-9_-]*):\s*(?:#.*)?$", line)
        if job:
            current = job.group(1)
            jobs.setdefault(current, [])
            continue
        match = STEP_NAME.match(line)
        if match and current is not None:
            jobs[current].append((match.group("name").strip().strip("'\""), ""))
            continue
        condition = STEP_IF.match(line)
        if condition and current is not None and jobs.get(current):
            name, _ = jobs[current][-1]
            jobs[current][-1] = (name, condition.group("condition").strip())
    return jobs


def signing_job(text: str) -> tuple[str, list[tuple[str, str]]]:
    """The job that builds the release APKs, as `(job_name, steps)`.

    Falls back to the whole file as one unnamed job when no job contains the
    build step, so the "has no step" findings still fire instead of the guard
    silently having nothing to check.
    """
    for name, steps in steps_by_job(text).items():
        labels = [label for label, _ in steps]
        if BUILD_STEP in labels or RESOLVE_STEP in labels:
            return name, steps
    return "(no job)", step_order(text)


def key_material_problems(tracked: list[str], ignored) -> list[str]:
    """No key material may be tracked, and the ignore rules must still hold.

    `tracked` is what git actually follows; `ignored(path)` answers whether the
    ignore rules cover a path. Both halves matter: a tracked keystore is already
    a leak, and a silently dropped `.gitignore` entry is the leak one commit
    away. A tracked file is reported even when it is also ignored, because
    tracking wins over ignoring and the author believes the file is private.
    """
    problems: list[str] = []
    for path in tracked:
        lowered = path.lower()
        if lowered.endswith(KEY_MATERIAL_SUFFIXES) or lowered.startswith(KEY_DIRECTORY):
            problems.append(
                f"{path} looks like release key material but is tracked in a public "
                "repository; move it outside the working tree and rotate it if it "
                "was ever pushed"
            )
    for description, probe in KEY_IGNORE_PROBES:
        if not ignored(probe):
            problems.append(
                f".gitignore no longer ignores {description} (probe {probe}); a generated "
                "keystore could be committed to a public repository"
            )
    return problems


def tracked_key_problems(root: Path) -> list[str]:
    """Read the two facts from git itself rather than from a snapshot.

    `--self-test` exercises `key_material_problems` against synthetic input; this
    is the wrapper that asks the real repository what it tracks and what it
    ignores. Parsing `git ls-files` with NUL separation keeps unusual paths from
    splitting a finding into noise.
    """
    listing = subprocess.run(
        ["git", "ls-files", "-z"], cwd=root, capture_output=True, check=False
    )
    if listing.returncode != 0:
        return ["cannot list tracked files: git ls-files failed"]
    tracked = [name for name in listing.stdout.split(b"\0") if name]

    def ignored(path: str) -> bool:
        return subprocess.run(
            ["git", "check-ignore", "-q", "--", path], cwd=root, check=False
        ).returncode == 0

    return key_material_problems([name.decode("utf-8", "replace") for name in tracked], ignored)


def workflow_problems(text: str) -> list[str]:
    """Everything the release workflow must not do, and must not track.

    `text` is passed in so the ordering and literal-credential rules are testable
    against synthetic workflows; `tracked_key_problems` reads the live repository.
    """
    problems: list[str] = []

    # Whole-file: neither of these belongs anywhere in a release workflow.
    if KEY_GENERATION.search(text):
        problems.append(
            "the release workflow generates a keystore with `keytool -genkey`; a "
            "throwaway key minted per run is not a release identity, so the job must "
            "fail closed when the persistent secrets are missing"
        )
    for pattern, label in (
        (LITERAL_PASSWORD_FLAG, "passes a literal signing password as a tool flag"),
        (LITERAL_PASSWORD_BINDING, "binds a literal signing credential"),
    ):
        found = pattern.search(text)
        if found:
            problems.append(
                f"the release workflow {label} ({found.group(0).strip()[:70]}); release "
                "signing credentials come from repository secrets only"
            )

    job_name, steps = signing_job(text)
    names = [label for label, _ in steps]
    missing = [wanted for wanted in (RESOLVE_STEP, BUILD_STEP, REMOVE_STEP) if wanted not in names]
    for wanted in missing:
        problems.append(f"the release workflow has no '{wanted}' step")
    if missing:
        return problems

    conditions = dict(steps)
    resolve, build, remove = (names.index(x) for x in (RESOLVE_STEP, BUILD_STEP, REMOVE_STEP))
    if resolve > build:
        problems.append(
            f"'{RESOLVE_STEP}' must run before '{BUILD_STEP}': the build signs with "
            "the material the resolve step writes"
        )
    if remove < build:
        problems.append(
            f"'{REMOVE_STEP}' must run after '{BUILD_STEP}': scrubbing the keystore "
            "before the build deletes the file the release variant requires"
        )
    if "always" not in conditions[REMOVE_STEP]:
        problems.append(
            f"'{REMOVE_STEP}' must keep its `if: always()` condition so a failed "
            "build still leaves the runner without the signing material"
        )
    problems.extend(ordering_problems(names, job_name))
    return problems


def ordering_problems(names: list[str], job_name: str) -> list[str]:
    """The secret gate runs before the build; the identity check before uploads.

    Presence alone was not enough to keep a bad release out: the gate has to
    precede the JDK/SDK/NDK setup or a keyless run still costs twenty minutes,
    and the identity check has to precede the uploads or a mis-signed artifact is
    already public by the time it is caught.
    """
    problems: list[str] = []
    where = f"job '{job_name}'"

    if GATE_STEP not in names:
        problems.append(
            f"in {where}, no '{GATE_STEP}' step: a release without the persistent "
            "keystore must fail before the toolchain setup, not after it"
        )
    elif BUILD_STEP in names and names.index(GATE_STEP) > names.index(BUILD_STEP):
        problems.append(
            f"in {where}, '{GATE_STEP}' must run before '{BUILD_STEP}' so a missing "
            "secret does not spend a full Android build first"
        )

    if IDENTITY_STEP not in names:
        problems.append(
            f"in {where}, no '{IDENTITY_STEP}' step: built APKs must be checked "
            "against release/signing-identity.json before anything is uploaded"
        )
        return problems

    identity = names.index(IDENTITY_STEP)
    if BUILD_STEP in names and identity < names.index(BUILD_STEP):
        problems.append(
            f"in {where}, '{IDENTITY_STEP}' must run after '{BUILD_STEP}': there is "
            "no APK to verify before the build"
        )
    uploads = [index for index, label in enumerate(names) if label.startswith("Upload ")]
    if uploads and identity > min(uploads):
        problems.append(
            f"in {where}, '{IDENTITY_STEP}' must run before the artifact upload steps, "
            "or a release carrying the wrong signing identity is published first"
        )
    return problems


def _accepted_workflow() -> str:
    """A whole Android release job in the exact shape this guard accepts.

    The guard owns these step names, so its positive fixture spells them out
    instead of reading production: a fixture copied from the file under test
    cannot show that file is wrong.
    """
    steps = [
        (GATE_STEP, ""),
        (RESOLVE_STEP, ""),
        (BUILD_STEP, ""),
        (REMOVE_STEP, "        if: always()"),
        (IDENTITY_STEP, ""),
        ("Upload Compose Android Artifacts", ""),
    ]
    lines: list[str] = []
    for name, extra in steps:
        lines.append(f"      - name: {name}")
        if extra:
            lines.append(extra)
    return "jobs:\n  android:\n    steps:\n" + "\n".join(lines) + "\n"


def _workflow_with(order: list[str]) -> str:
    body = "\n".join(f"      - name: {name}" for name in order)
    return f"jobs:\n  android:\n    steps:\n{body}\n"


class Fixture(unittest.TestCase):
    """Planted regressions: the order must bite, and the good order must pass."""

    def test_the_real_workflow_passes(self) -> None:
        text = (ROOT / WORKFLOW).read_text(encoding="utf-8")
        self.assertEqual(workflow_problems(text), [])

    def test_the_accepted_shape_passes(self) -> None:
        self.assertEqual(workflow_problems(_accepted_workflow()), [])

    def test_generating_a_key_in_ci_is_rejected(self) -> None:
        """The exact defect REL-0760 removed must not be able to come back.

        This is the shape the fallback branch had: a `keytool -genkeypair` with
        a literal password, reached when the four secrets were absent.
        """
        text = _accepted_workflow() + (
            "            keytool -genkeypair -v \\\n"
            '              -keystore "$KEYSTORE_DIR/release.jks" \\\n'
            '              -storepass "musicfrog-release-ci" \\\n'
        )
        problems = workflow_problems(text)
        self.assertTrue(any("keytool -genkey" in item for item in problems), problems)
        self.assertTrue(
            any("literal signing password" in item for item in problems), problems
        )

    def test_a_literal_credential_binding_is_rejected(self) -> None:
        text = _accepted_workflow().replace(
            f"      - name: {RESOLVE_STEP}",
            f"      - name: {RESOLVE_STEP}\n"
            "        env:\n"
            f'          RELEASE_KEYSTORE_PASSWORD: "static-ci-password"\n',
        )
        problems = workflow_problems(text)
        self.assertTrue(any("literal signing credential" in item for item in problems), problems)

    def test_a_secret_reference_is_not_a_literal(self) -> None:
        """`secrets.X` and `${VAR}` are the legal forms; the guard must not flag them."""
        text = _accepted_workflow().replace(
            f"      - name: {RESOLVE_STEP}",
            f"      - name: {RESOLVE_STEP}\n"
            "        env:\n"
            "          RELEASE_KEYSTORE_PASSWORD: ${{ secrets.RELEASE_KEYSTORE_PASSWORD }}\n"
            '          RELEASE_KEY_ALIAS: "${RELEASE_KEY_ALIAS}"\n',
        )
        self.assertEqual(workflow_problems(text), [])

    def test_a_tracked_keystore_is_rejected(self) -> None:
        """The repository is public: a tracked key file is a leaked identity."""
        problems = key_material_problems(["release/musicfrog.jks"], lambda path: True)
        self.assertTrue(any("tracked in a public repository" in p for p in problems), problems)

    def test_a_tracked_file_under_secrets_is_rejected(self) -> None:
        """`secrets/` being ignored does not excuse a file git already tracks."""
        problems = key_material_problems(["secrets/release.p12"], lambda path: True)
        self.assertTrue(any("tracked in a public repository" in p for p in problems), problems)

    def test_source_files_are_not_key_material(self) -> None:
        """`release-keystore-evidence.sh` is a procedure script, not a key."""
        problems = key_material_problems(
            ["scripts/blocked/release-keystore-evidence.sh",
             "release/signing-identity.json",
             "docs/RELEASE_ECOSYSTEM.md"],
            lambda path: True,
        )
        self.assertEqual(problems, [])

    def test_a_dropped_ignore_rule_is_rejected(self) -> None:
        """A silently narrowed `.gitignore` is the leak one commit away."""
        problems = key_material_problems([], lambda path: False)
        self.assertEqual(len(problems), len(KEY_IGNORE_PROBES), problems)
        self.assertTrue(all("no longer ignores" in p for p in problems), problems)

    def test_the_live_repository_satisfies_both_halves(self) -> None:
        """Real git state: nothing key-shaped tracked, and every rule active."""
        self.assertEqual(tracked_key_problems(ROOT), [])

    def test_the_bootstrap_script_never_prints_key_material(self) -> None:
        """The helper that mints the key must not echo it into a log or terminal."""
        script = ROOT / "scripts" / "release-bootstrap-keystore.sh"
        self.assertTrue(script.is_file(), "scripts/release-bootstrap-keystore.sh is missing")
        text = script.read_text(encoding="utf-8")
        self.assertIn("-storepass:env", text)
        self.assertIn("-keypass:env", text)
        self.assertNotIn('-storepass "', text)
        self.assertIn("umask 077", text)

    def test_a_missing_secret_gate_is_rejected(self) -> None:
        text = _accepted_workflow().replace(
            f"      - name: {GATE_STEP}\n", "", 1
        )
        problems = workflow_problems(text)
        self.assertTrue(any(GATE_STEP in item for item in problems), problems)

    def test_a_gate_that_runs_after_the_build_is_rejected(self) -> None:
        """Ordering is the whole point: a late gate still costs a full build."""
        text = _accepted_workflow().replace(
            f"      - name: {GATE_STEP}\n", "", 1
        ) + f"      - name: {GATE_STEP}\n"
        problems = workflow_problems(text)
        self.assertTrue(
            any(f"'{GATE_STEP}' must run before" in item for item in problems), problems
        )

    def test_a_missing_identity_step_is_rejected(self) -> None:
        text = _accepted_workflow().replace(f"      - name: {IDENTITY_STEP}\n", "", 1)
        problems = workflow_problems(text)
        self.assertTrue(any(IDENTITY_STEP in item for item in problems), problems)

    def test_verifying_after_the_upload_is_rejected(self) -> None:
        """A wrong identity caught after upload is already a published release."""
        upload = "      - name: Upload Compose Android Artifacts\n"
        text = _accepted_workflow().replace(f"      - name: {IDENTITY_STEP}\n", "", 1)
        text = text.replace(upload, upload + f"      - name: {IDENTITY_STEP}\n", 1)
        problems = workflow_problems(text)
        self.assertTrue(
            any("before the artifact upload" in item for item in problems), problems
        )

    def test_another_jobs_upload_does_not_trigger_the_identity_rule(self) -> None:
        """`Upload Desktop Artifacts` legitimately precedes every Android step.

        The first version of this rule scanned the whole file and so reported the
        real, correct workflow as broken: scoping to the signing job is what makes
        the rule usable.
        """
        android_steps = _accepted_workflow().partition("    steps:\n")[2]
        text = (
            "jobs:\n"
            "  build-desktop:\n"
            "    steps:\n"
            "      - name: Build desktop\n"
            "      - name: Upload Desktop Artifacts\n"
            "  build-android:\n"
            "    steps:\n"
            + android_steps
        )
        self.assertEqual(workflow_problems(text), [])

    def test_removing_before_the_build_is_rejected(self) -> None:
        problems = workflow_problems(
            _workflow_with([RESOLVE_STEP, REMOVE_STEP, BUILD_STEP])
        )
        self.assertTrue(any("must run after" in problem for problem in problems))

    def test_resolving_after_the_build_is_rejected(self) -> None:
        problems = workflow_problems(
            _workflow_with([BUILD_STEP, RESOLVE_STEP, REMOVE_STEP])
        )
        self.assertTrue(any("must run before" in problem for problem in problems))

    def test_a_missing_removal_step_is_rejected(self) -> None:
        problems = workflow_problems(_workflow_with([RESOLVE_STEP, BUILD_STEP]))
        self.assertTrue(any(REMOVE_STEP in problem for problem in problems))

    def test_a_removal_without_always_is_rejected(self) -> None:
        text = (
            "jobs:\n  android:\n    steps:\n"
            f"      - name: {RESOLVE_STEP}\n"
            f"      - name: {BUILD_STEP}\n"
            f"      - name: {REMOVE_STEP}\n"
            "        if: success()\n"
        )
        problems = workflow_problems(text)
        self.assertTrue(any("always" in problem for problem in problems))


def self_test() -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Fixture)
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    if not result.wasSuccessful():
        return 1
    print("release signing material guard self-test: PASS")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--mode", default="enforce", choices=["enforce", "report"])
    arguments = parser.parse_args()
    if arguments.self_test:
        return self_test()

    text = (ROOT / WORKFLOW).read_text(encoding="utf-8")
    problems = workflow_problems(text) + tracked_key_problems(ROOT)
    if problems:
        print("release signing material guard: FAILED", file=sys.stderr)
        for problem in problems:
            print(f"- {problem}", file=sys.stderr)
        return 1
    print(
        "release signing material guard: OK (the keystore outlives the build that "
        "signs with it, the runner is scrubbed afterwards, and no key material is "
        "tracked in this public repository)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
