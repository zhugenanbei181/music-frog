"""Regression tests for the tag-only expensive CI policy."""

import importlib.util
from pathlib import Path
import tempfile
import unittest

QUALITY = Path(__file__).resolve().parents[1]
ROOT = QUALITY.parents[1]
SPEC = importlib.util.spec_from_file_location(
    "ci_trigger_guard",
    QUALITY / "ci-trigger-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GUARD)
OWNERSHIP_SPEC = importlib.util.spec_from_file_location(
    "structure_gate_ownership_for_ci_trigger_test",
    QUALITY / "structure_gate_ownership.py",
)
assert OWNERSHIP_SPEC is not None and OWNERSHIP_SPEC.loader is not None
OWNERSHIP = importlib.util.module_from_spec(OWNERSHIP_SPEC)
OWNERSHIP_SPEC.loader.exec_module(OWNERSHIP)

REAL_WORKFLOW = (ROOT / ".github/workflows/main-gate.yml").read_text(encoding="utf-8")
REAL_GATE = (ROOT / "scripts/quality/check-structure.sh").read_text(encoding="utf-8")


def write_workflows(root: Path, *, android_events: str = "  workflow_dispatch:\n") -> None:
    workflows = root / ".github/workflows"
    workflows.mkdir(parents=True)
    for filename in (GUARD.DEV_GATE, GUARD.DEV_CAPTURE, GUARD.DEV_REPEAT, "verify-071-slice.yml", "verify-maintenance-platform.yml"):
        (workflows / filename).write_text(
            (ROOT / ".github/workflows" / filename).read_text(encoding="utf-8"), encoding="utf-8"
        )
    (workflows / "main-gate.yml").write_text(
        "on:\n  push:\n    branches: [main]\njobs:\n  guards:\n"
        f'    env:\n      {OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"\n'
        "    steps:\n      - run: bash scripts/quality/check-structure.sh\n",
        encoding="utf-8",
    )
    (root / "scripts/quality").mkdir(parents=True)
    (root / "scripts/quality/check-structure.sh").write_text(
        f"gate {OWNERSHIP.RUSTDOC_DOCS}\n", encoding="utf-8"
    )
    (workflows / "release.yml").write_text(
        'on:\n  push:\n    tags:\n      - "v*"\njobs:\n'
        '  validate-release-ref:\n'
        '    steps:\n'
        '      - run: python3 scripts/quality/android-product-identity-guard.py --release-tag "$GITHUB_REF_NAME"\n'
        '  test-gate:\n'
        '    needs: [validate-release-ref]\n'
        '    uses: ./.github/workflows/test.yml\n'
        '  build-desktop:\n'
        '    needs: [test-gate]\n'
        '  build-android:\n'
        '    needs: [test-gate]\n', encoding="utf-8"
    )
    (workflows / "test.yml").write_text(
        "on:\n  workflow_call:\njobs:\n  test:\n"
        "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')\n",
        encoding="utf-8",
    )
    (workflows / "ecosystem-gate.yml").write_text(
        "on:\n  workflow_dispatch:\njobs:\n  run:\n"
        "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')\n",
        encoding="utf-8",
    )
    (workflows / "release-neutral-crates.yml").write_text(
        neutral_workflow_text(), encoding="utf-8"
    )
    for name in ("android-device.yml", "android.yml", "bevy.yml", "parity.yml"):
        (workflows / name).write_text(
            f"on:\n{android_events}jobs:\n  run:\n"
            "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')\n",
            encoding="utf-8",
        )


class DevAcceptanceRules(unittest.TestCase):
    def test_audit_is_a_fixed_read_only_full_history_checkout(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            path = root / ".github/workflows/verify-071-slice.yml"
            original = path.read_text(encoding="utf-8")
            self.assertNotIn("upload-artifact", original)
            self.assertNotIn("secrets.", original)
            self.assertIn("persist-credentials: false", original)
            self.assertNotIn("Unexpected maintenance control", GUARD.source_problems(root))
            for before, after in [
                ("contents: read", "contents: write"),
                ("ref: 085dac1fb20a32a87b04284a8b37978507903528", "ref: dev"),
                ("branches: [dev]", "branches: [main]"),
                ("fetch-depth: 0", "fetch-depth: 1"),
                ("persist-credentials: false", "persist-credentials: true"),
                ("    steps:", "    steps:\n      - uses: actions/upload-artifact@v4"),
                ("unshare --net", "env"),
            ]:
                self.assertIn(before, original)
                path.write_text(original.replace(before, after), encoding="utf-8")
                self.assertIn("Unexpected maintenance control", GUARD.source_problems(root))

    def test_platform_is_a_fixed_read_only_full_history_checkout(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            path = root / ".github/workflows/verify-maintenance-platform.yml"
            original = path.read_text(encoding="utf-8")
            self.assertNotIn("upload-artifact", original)
            self.assertNotIn("secrets.", original)
            self.assertIn("persist-credentials: false", original)
            self.assertNotIn("Unexpected pinned maintenance platform control", GUARD.source_problems(root))
            for before, after in [
                ("contents: read", "contents: write"),
                ("ref: 085dac1fb20a32a87b04284a8b37978507903528", "ref: dev"),
                ("branches: [dev]", "branches: [main]"),
                ("fetch-depth: 0", "fetch-depth: 1"),
                ("persist-credentials: false", "persist-credentials: true"),
                ("    steps:", "    steps:\n      - uses: actions/upload-artifact@v4"),
                ("c490d1f651828d2cb90288f58736ebf17058276e", "c490d1f651828d2cb90288f58736ebf17058276f"),
            ]:
                self.assertIn(before, original)
                path.write_text(original.replace(before, after), encoding="utf-8")
                self.assertIn("Unexpected pinned maintenance platform control", GUARD.source_problems(root))

    def test_repeat_is_pinned_and_has_no_upload_or_broad_trigger(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            path = root / ".github/workflows" / GUARD.DEV_REPEAT
            original = path.read_text(encoding="utf-8")
            self.assertIn("branches: [dev]", original)
            self.assertIn("paths: [.github/workflows/dev-repeat.yml]", original)
            self.assertIn(GUARD.DEV_CONDITION, original)
            self.assertIn("contents: read", original)
            self.assertNotIn("upload-artifact", original)
            self.assertNotIn("secrets.", original)
            self.assertFalse(any("dev-repeat.yml" in p for p in GUARD.source_problems(root)))
            for changed in (original.replace("[dev]", "[main]"), original.replace("contents: read", "contents: write"),
                            original + "      - uses: actions/upload-artifact@v4\n"):
                path.write_text(changed, encoding="utf-8")
                self.assertTrue(any("dev-repeat.yml" in p for p in GUARD.source_problems(root)))


    def test_dev_capture_is_sequential_and_ephemeral(self):
        source = (ROOT / ".github/workflows" / GUARD.DEV_CAPTURE).read_text(encoding="utf-8")
        self.assertEqual(GUARD.dev_acceptance_problems(source, GUARD.DEV_CAPTURE), [])
        for actual, replacement in (
            ("branches: [dev]", "branches: [main]"),
            ("paths: [.github/workflows/dev-capture.yml]", "paths: ['**']"),
            ("contents: read", "contents: write"),
            ("refs/heads/dev", "refs/heads/main"),
            ("persist-credentials: false", "persist-credentials: true"),
            ("    env:", "    strategy:\n      max-parallel: 3\n    env:"),
            ("if (( result != 0 )); then", "if false; then"),
            ("stage_proxy_layout_matrix.py --shared", "stage_proxy_layout_matrix.py"),
            ("INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared", "INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=other"),
            ("verify_batch grid", "verify_batch default"),
            ("verify_batch compact-list", "verify_batch default"),
            ("verify_batch default", "verify_batch compact-list"),
            ("trial_viewport_coverage.py", "missing.py"),
            ('exit "$coverage"', "exit 0"),
            ("sudo unshare --net --", "env"),
            ("CARGO_NET_OFFLINE=true", "CARGO_NET_OFFLINE=false"),
            ("INFILTRATOR_CAPTURE_MATRIX", "IGNORED"),
            ('--run "$run" --enforce', '--report'),
            ("for SURFACE in slint iced bevy; do", "for SURFACE in slint iced; do"),
            ('cmp -s "$input"', 'echo "$input"'),
            ("git diff --exit-code --quiet HEAD", "echo ignored"),
            ("verify_formal_capture.py", "missing.py"),
            ('exit "$failed"', "exit 0"),
            ("formal.begin", "ignored"),
            ("enforce receipt-freshness-guard", "echo ignored"),
            ("enforce slint-dock-material-guard", "echo ignored"),
            ("enforce capture-corpus-integrity-guard", "echo ignored"),
            ("enforce screenshot-identity-guard", "echo ignored"),
            ('--target-dir "$cache"', '--target-dir /tmp'),
            ("ubuntu-26.04", "self-hosted"),
            ("    steps:", "    steps:\n      - uses: actions/upload-artifact@v7"),
            ("    steps:", "    steps:\n      - run: bash scripts/ci-free-disk.sh"),
            ("    steps:", "    steps:\n      - run: echo secrets.EXAMPLE"),
        ):
            with self.subTest(replacement=replacement):
                self.assertIn(actual, source)
                mutated = source.replace(actual, replacement, 1)
                self.assertTrue(GUARD.dev_acceptance_problems(mutated, GUARD.DEV_CAPTURE))

    def test_dev_exception_has_no_other_entry_points(self):
        source = (ROOT / ".github/workflows" / GUARD.DEV_GATE).read_text(encoding="utf-8")
        self.assertEqual(GUARD.dev_acceptance_problems(source), [])
        for actual, replacement in (
            ("--bin export_page_structure", "--bins"),
            ("--test-threads 4 --no-fail-fast", "--test-threads 4 --no-run"),
            ("--check-export", "--self-test"),
            ("cargo fmt --all --check", "echo skipped"),
            ("fetch-depth: 0", "fetch-depth: 1"),
            ("run: bash scripts/quality/check-structure.sh", "run: echo skipped"),
            ("--release-tag v0.71.0", "--release-tag v0.70.0"),
            ("branches: [dev]", "branches: [main]"),
            ("branches: [dev]", "tags: ['v*']"),
            ("  push:", "  workflow_dispatch:\\n  push:"),
            ("paths: [.github/workflows/dev-acceptance.yml]", "paths: ['**']"),
            ("contents: read", "contents: write"),
            ("cancel-in-progress: true", "cancel-in-progress: false"),
            ("refs/heads/dev", "refs/heads/main"),
            ("timeout-minutes: 90", "timeout-minutes: 900"),
            ("max-parallel: 2", "max-parallel: 30"),
            ("persist-credentials: false", "persist-credentials: true"),
            ("windows-latest", "self-hosted"),
            ("  windows:", "  extra:\\n    runs-on: self-hosted\\n  windows:"),
            ("    steps:", "    permissions: write-all\\n    steps:"),
            ("    steps:", "    steps:\\n      - run: cargo publish"),
            ("    steps:", "    steps:\\n      - uses: actions/upload-artifact@v4"),
            ("    steps:", "    steps:\\n      - run: echo secrets.EXAMPLE"),
        ):
            with self.subTest(replacement=replacement):
                self.assertIn(actual, source)
                self.assertTrue(GUARD.dev_acceptance_problems(source.replace(actual, replacement, 1)))


class CiTriggerRules(unittest.TestCase):
    def test_repository_workflows_are_tag_gated(self):
        self.assertEqual(GUARD.source_problems(), [])

    def test_a_planted_workflow_tree_passes_the_no_compile_policy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            problems = GUARD.source_problems(root)
        self.assertEqual(problems, [])

    def test_non_tag_automatic_trigger_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root, android_events="  push:\n    branches: [main]\n")
            problems = GUARD.source_problems(root)
        self.assertTrue(any("android.yml events" in problem for problem in problems))

    def test_release_branch_trigger_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            release = root / ".github/workflows/release.yml"
            release.write_text(
                release.read_text(encoding="utf-8").replace(
                    '    tags:\n      - "v*"', '    branches: [main]\n'
                ),
                encoding="utf-8",
            )
            problems = GUARD.source_problems(root)
        self.assertTrue(any("release.yml push trigger" in problem for problem in problems))

    def test_release_test_gate_must_wait_for_exact_tag_validation(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            release = root / ".github/workflows/release.yml"
            release.write_text(
                release.read_text(encoding="utf-8").replace(
                    "needs: [validate-release-ref]", "needs: [some-other-job]"
                ),
                encoding="utf-8",
            )
            problems = GUARD.source_problems(root)
        self.assertTrue(any("test-gate must wait" in problem for problem in problems))

    def test_each_job_must_be_tag_gated(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            android = root / ".github/workflows/android.yml"
            android.write_text(
                android.read_text(encoding="utf-8").replace(
                    "  run:\n    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')\n",
                    "  dispatch-check:\n"
                    "    if: github.ref_type == 'tag' && startsWith(github.ref_name, 'v')\n"
                    "  android-build:\n"
                    "    runs-on: ubuntu-latest\n",
                ),
                encoding="utf-8",
            )
            problems = GUARD.source_problems(root)
        self.assertTrue(
            any("android.yml job 'android-build'" in problem for problem in problems)
        )


def neutral_workflow_text() -> str:
    """A minimal workflow that satisfies the neutral release policy."""
    return (
        "on:\n"
        "  push:\n"
        "    tags:\n"
        '      - "v*"\n'
        "  workflow_dispatch:\n"
        "jobs:\n"
        "  validate-topology:\n"
        f"{GUARD.NEUTRAL_RELEASE_JOB_CONDITION}\n"
        "    steps:\n"
        "      - run: python3 scripts/quality/publish-order-guard.py\n"
        "  publish:\n"
        f"{GUARD.NEUTRAL_RELEASE_PUBLISH_CONDITION}\n"
        "    env:\n"
        "      CARGO_REGISTRY_TOKEN: ${{ secrets.CARGO_REGISTRY_TOKEN }}\n"
        "    steps:\n"
        "      - name: Require the crates.io API token\n"
        "        shell: bash\n"
        "        run: |\n"
        '          if [ -z "${CARGO_REGISTRY_TOKEN:-}" ]; then\n'
        "            echo \"missing token\"\n"
        "            exit 1\n"
        "          fi\n"
    )


class NeutralReleaseWorkflowRules(unittest.TestCase):
    def test_neutral_release_workflow_is_registered(self):
        self.assertEqual(
            GUARD.EXPECTED_EVENTS[GUARD.NEUTRAL_RELEASE_WORKFLOW],
            {"push", "workflow_dispatch"},
        )

    def test_neutral_release_workflow_declares_the_expected_events(self):
        self.assertEqual(
            GUARD.top_level_events(neutral_workflow_text()),
            {"push", "workflow_dispatch"},
        )

    def test_compliant_neutral_release_workflow_is_accepted(self):
        self.assertEqual(GUARD.neutral_release_problems(neutral_workflow_text()), [])

    def test_branch_push_trigger_is_rejected(self):
        text = neutral_workflow_text().replace(
            '    tags:\n      - "v*"', "    branches: [main]\n"
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("push trigger must match v* tags only" in p for p in problems))

    def test_ungated_job_is_rejected(self):
        text = neutral_workflow_text().replace(
            f"{GUARD.NEUTRAL_RELEASE_JOB_CONDITION}\n", ""
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("must skip non-v* refs" in p for p in problems))

    def test_publish_job_must_be_gated_on_a_tag_push(self):
        text = neutral_workflow_text().replace(
            GUARD.NEUTRAL_RELEASE_PUBLISH_CONDITION,
            GUARD.NEUTRAL_RELEASE_JOB_CONDITION,
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("must gate its publish job on a v* tag push" in p for p in problems))

    def test_publish_job_must_read_the_token_secret(self):
        text = neutral_workflow_text().replace(
            "      CARGO_REGISTRY_TOKEN: ${{ secrets.CARGO_REGISTRY_TOKEN }}\n", ""
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("secrets.CARGO_REGISTRY_TOKEN" in p for p in problems))

    def test_publish_job_must_fail_loudly_without_the_token(self):
        text = neutral_workflow_text().replace("            exit 1\n", "")
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("must fail loudly" in p for p in problems))

    def test_raw_cargo_publish_is_rejected(self):
        text = neutral_workflow_text().replace(
            "      - run: python3 scripts/quality/publish-order-guard.py",
            "      - run: cargo publish -p lurker-core-contract",
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("not through a raw cargo publish" in p for p in problems))

    def test_command_line_token_is_rejected(self):
        text = neutral_workflow_text().replace(
            "      - run: python3 scripts/quality/publish-order-guard.py",
            "      - run: cargo publish --token $TOKEN",
        )
        problems = GUARD.neutral_release_problems(text)
        self.assertTrue(any("must not pass a crates.io token" in p for p in problems))


class NoCompileGateRules(unittest.TestCase):
    """The workflow declares the skip; the docs leg must still exist elsewhere."""

    def test_the_real_workflow_declares_the_env_exactly_once(self):
        problems = GUARD.no_compilation_gate_problems(REAL_WORKFLOW, REAL_GATE)
        self.assertEqual(problems, [])
        self.assertEqual(
            GUARD.NO_COMPILE_ENV_DECLARATION.findall(REAL_WORKFLOW), ["1"]
        )
        self.assertEqual(
            GUARD.NO_COMPILE_GATE_ENV, OWNERSHIP.NO_COMPILE_GATE_ENV
        )
        self.assertEqual(GUARD.SKIP_EXIT_CODE, OWNERSHIP.SKIP_EXIT_CODE)

    def test_removing_the_env_declaration_is_caught(self):
        text = REAL_WORKFLOW.replace(
            f'          {OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"\n', ""
        )
        self.assertNotIn(OWNERSHIP.NO_COMPILE_GATE_ENV, text)
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(
            any("must declare" in problem and OWNERSHIP.NO_COMPILE_GATE_ENV in problem
                for problem in problems),
            problems,
        )

    def test_two_env_declarations_are_caught(self):
        text = REAL_WORKFLOW.replace(
            f'          {OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"\n',
            f'          {OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"\n'
            f'          {OWNERSHIP.NO_COMPILE_GATE_ENV}: "true"\n',
        )
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(any("exactly once" in problem for problem in problems), problems)

    def test_an_untruthful_env_value_is_caught(self):
        text = REAL_WORKFLOW.replace(
            f'{OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"',
            f'{OWNERSHIP.NO_COMPILE_GATE_ENV}: "0"',
        )
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(any("truthful value" in problem for problem in problems), problems)

    def test_a_renamed_env_declaration_is_caught(self):
        text = REAL_WORKFLOW.replace(
            OWNERSHIP.NO_COMPILE_GATE_ENV, "MUSICFROG_SOME_OTHER_GATE"
        )
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(
            any("must declare" in problem for problem in problems), problems
        )

    def test_removing_the_docs_leg_from_check_structure_is_caught(self):
        gate = REAL_GATE.replace(
            "gate python3 scripts/quality/rustdoc-guard.py --mode docs\n", ""
        )
        self.assertNotIn(OWNERSHIP.RUSTDOC_DOCS, gate)
        problems = GUARD.no_compilation_gate_problems(REAL_WORKFLOW, gate)
        self.assertTrue(
            any("must remain registered in check-structure.sh" in problem
                for problem in problems),
            problems,
        )

    def test_the_docs_leg_is_registered_in_ownership_for_typed_skips(self):
        self.assertTrue(OWNERSHIP.may_skip(OWNERSHIP.RUSTDOC_DOCS))
        self.assertEqual(GUARD.RUSTDOC_DOCS, OWNERSHIP.RUSTDOC_DOCS)
        reason = OWNERSHIP.skip_reason(OWNERSHIP.RUSTDOC_DOCS)
        assert reason is not None
        self.assertIn("main-gate.yml", reason)

    def test_a_cargo_doc_comment_does_not_trigger_the_no_compile_regex(self):
        self.assertIn("cargo doc", REAL_WORKFLOW)
        self.assertTrue(
            GUARD.NO_COMPILE_FORBIDDEN_CARGO_DOC.search(REAL_WORKFLOW)
        )
        self.assertEqual(GUARD.no_compilation_gate_problems(REAL_WORKFLOW, REAL_GATE), [])

    def test_a_cargo_build_comment_still_triggers_the_original_regex(self):
        text = REAL_WORKFLOW.replace(
            "# `rustdoc-guard.py --mode docs` skips its cargo doc build half here and",
            "# The gate forbids cargo build in this workflow",
        )
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(
            any("must not compile or run tests" in problem for problem in problems),
            problems,
        )

    def test_a_real_cargo_doc_command_is_rejected(self):
        text = REAL_WORKFLOW.replace(
            "        run: bash scripts/quality/check-structure.sh",
            "        run: cargo doc --all-features --no-deps",
        )
        problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
        self.assertTrue(
            any("must not compile or run tests" in problem for problem in problems),
            problems,
        )

    def test_the_existing_forbidden_verbs_are_still_rejected(self):
        for verb in ("build", "check", "clippy", "nextest", "test", "run", "zigbuild"):
            with self.subTest(verb=verb):
                text = REAL_WORKFLOW.replace(
                    "        run: bash scripts/quality/check-structure.sh",
                    f"        run: cargo {verb} -p demo",
                )
                problems = GUARD.no_compilation_gate_problems(text, REAL_GATE)
                self.assertTrue(
                    any("must not compile or run tests" in problem
                        for problem in problems),
                    problems,
                )

    def test_planted_workflow_tree_without_env_is_red(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            workflow = root / ".github/workflows/main-gate.yml"
            workflow.write_text(
                workflow.read_text(encoding="utf-8").replace(
                    f'      {OWNERSHIP.NO_COMPILE_GATE_ENV}: "1"\n', ""
                ),
                encoding="utf-8",
            )
            problems = GUARD.source_problems(root)
        self.assertTrue(
            any("must declare" in problem for problem in problems), problems
        )

    def test_planted_workflow_tree_without_docs_leg_is_red(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_workflows(root)
            gate = root / "scripts/quality/check-structure.sh"
            gate.write_text("", encoding="utf-8")
            problems = GUARD.source_problems(root)
        self.assertTrue(
            any("must remain registered" in problem for problem in problems),
            problems,
        )


def history_job_text(checkout_with: str) -> str:
    """One job that runs the structure gate, with the given checkout options."""
    return (
        "on:\n  push:\n    branches: [main]\njobs:\n  guards:\n"
        "    steps:\n"
        "      - name: Checkout\n"
        "        uses: actions/checkout@v7.0.1\n"
        f"{checkout_with}"
        "      - run: bash scripts/quality/check-structure.sh\n"
    )


class HistoryCheckoutRules(unittest.TestCase):
    """A job that asks a history question must not check out shallow."""

    def test_the_real_workflows_fetch_history_where_guards_need_it(self):
        problems: list[str] = []
        for name in (
            "main-gate.yml",
            "test.yml",
            "bevy.yml",
            "parity.yml",
            "ecosystem-gate.yml",
        ):
            text = (ROOT / ".github/workflows" / name).read_text(encoding="utf-8")
            problems.extend(GUARD.shallow_checkout_problems(text, name))
        self.assertEqual(problems, [])

    def test_the_shallow_default_is_rejected(self):
        problems = GUARD.shallow_checkout_problems(history_job_text(""), "gate.yml")
        self.assertTrue(
            any("shallow fetch-depth: 1 default" in item for item in problems),
            problems,
        )

    def test_a_truncated_depth_is_rejected(self):
        problems = GUARD.shallow_checkout_problems(
            history_job_text("        with:\n          fetch-depth: 50\n"), "gate.yml"
        )
        self.assertTrue(any("fetch-depth '50'" in item for item in problems), problems)

    def test_full_history_is_accepted(self):
        problems = GUARD.shallow_checkout_problems(
            history_job_text("        with:\n          fetch-depth: 0\n"), "gate.yml"
        )
        self.assertEqual(problems, [])

    def test_a_job_without_a_history_command_needs_no_history(self):
        text = (
            "on:\n  push:\n    tags:\n      - \"v*\"\njobs:\n  build:\n"
            "    steps:\n      - uses: actions/checkout@v7.0.1\n"
            "      - run: cargo build --release\n"
        )
        self.assertEqual(GUARD.shallow_checkout_problems(text, "build.yml"), [])

    def test_a_comment_mention_does_not_demand_history(self):
        text = (
            "on:\n  push:\n    branches: [main]\njobs:\n  docs:\n"
            "    steps:\n      - uses: actions/checkout@v7.0.1\n"
            "      # this job never runs scripts/quality/check-structure.sh\n"
            "      - run: echo hello\n"
        )
        self.assertEqual(GUARD.shallow_checkout_problems(text, "docs.yml"), [])

    def test_removing_the_depth_from_a_real_workflow_is_caught(self):
        text = (ROOT / ".github/workflows/main-gate.yml").read_text(encoding="utf-8")
        stripped = text.replace("        with:\n          fetch-depth: 0\n", "", 1)
        self.assertNotEqual(stripped, text)
        problems = GUARD.shallow_checkout_problems(stripped, "main-gate.yml")
        self.assertTrue(any("fetch-depth" in item for item in problems), problems)


if __name__ == "__main__":
    unittest.main()
