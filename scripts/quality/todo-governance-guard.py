#!/usr/bin/env python3
"""Validate the single document and TODO governance contract."""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import tempfile
import unittest
from dataclasses import dataclass

ROOT = pathlib.Path(__file__).resolve().parents[2]
BOARDS = (
    pathlib.Path("todos/CODE_TODO.md"),
    pathlib.Path("todos/CODE_TODO_PAST.md"),
    pathlib.Path("todos/CODE_TODO_BLOCKED.md"),
    pathlib.Path("todos/CODE_TODO_FUTURE.md"),
)
CONTRACT_DOC = pathlib.Path("docs/DOCUMENT_AND_TODO_GOVERNANCE.md")
DOC_MAP = pathlib.Path("docs/README.md")
ROADMAP = pathlib.Path("TODO.md")
CHECKBOX_ID = re.compile(r"^- \[[ x]\] ([A-Z][A-Za-z0-9._-]*)\b")
TABLE_ID = re.compile(r"^\|\s*`([A-Z][A-Za-z0-9._-]*)`\s*\|")
DETAIL_ID = re.compile(r"^- `([A-Z][A-Za-z0-9._-]*)` ")
FIELD = re.compile(r"\[(release|surface|class|fix-by|arch|arch-by):\s*([^\]]+)\]")
VERSION = re.compile(r"^\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z.-]+)?$")
ROADMAP_ROW = re.compile(r"^\|\s*\*\*(\d+\.\d+(?:\.\d+)?)\*\*\s*\|", re.M)
SURFACES = {"core", "iced", "bevy", "slint", "nsh", "android", "host", "infra", "mixed"}
CLASSES = {"feature", "bug", "architecture", "evidence"}
ARCH_RISKS = {"yes", "no"}
RESERVED_IDS = {"Integrated", "InProgress", "Ready", "Planned", "Blocked"}
OBSOLETE_DOC = re.compile(r"(?:^|[-_])(?:OLD|CURRENT_OLD|FINAL_OLD)(?:[-_.]|$)", re.I)
SKIP_DOC_PARTS = {".git", ".private", ".evidence", "target", "build", "out", "vendor", "archive"}


@dataclass(frozen=True)
class TaskLine:
    path: pathlib.Path
    line: int
    task_id: str
    text: str


def task_lines(path: pathlib.Path) -> list[TaskLine]:
    result: list[TaskLine] = []
    for number, text in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        match = TABLE_ID.match(text) or CHECKBOX_ID.match(text) or DETAIL_ID.match(text)
        if match and match.group(1) not in RESERVED_IDS:
            if DETAIL_ID.match(text) and (
                re.search(r"\b\d+\s*pt\b", text) is None
                or re.search(r"\b(?:Integrated|InProgress|Ready|Planned|Blocked)\b", text) is None
            ):
                continue
            result.append(TaskLine(path, number, match.group(1), text))
    return result


def fields(text: str) -> dict[str, str]:
    return {key: value.strip() for key, value in FIELD.findall(text)}


def duplicate_fields(text: str) -> list[str]:
    counts: dict[str, int] = {}
    for key, _ in FIELD.findall(text):
        counts[key] = counts.get(key, 0) + 1
    return [key for key, count in counts.items() if count > 1]


def version_tuple(value: str) -> tuple[int, int, int] | None:
    match = re.fullmatch(r"(\d+)\.(\d+)(?:\.(\d+))?(?:-[0-9A-Za-z.-]+)?", value)
    if match is None:
        return None
    return tuple(int(part or 0) for part in match.groups())


def version_text(parts: tuple[int, int, int], original: str) -> str:
    if original.count(".") == 1:
        return f"{parts[0]}.{parts[1]}"
    return f"{parts[0]}.{parts[1]}.{parts[2]}"


def expected_fix_window(release: str) -> tuple[str, str] | None:
    parsed = version_tuple(release)
    if parsed is None:
        return None
    major, minor, _ = parsed
    next_version = (major, minor + 1, 0)
    architecture_limit = (major, minor + 3, 0)
    return version_text(next_version, release), version_text(architecture_limit, release)


def within_architecture_window(release: str, deadline: str) -> bool:
    release_parts = version_tuple(release)
    deadline_parts = version_tuple(deadline)
    window = expected_fix_window(release)
    if release_parts is None or deadline_parts is None or window is None:
        return False
    limit_parts = version_tuple(window[1])
    assert limit_parts is not None
    return release_parts <= deadline_parts <= limit_parts


def roadmap_versions(root: pathlib.Path = ROOT) -> set[str]:
    """The milestone versions the roadmap ladder publishes.

    `TODO.md` carries the single version ladder of this project: every row of
    the "版本迭代路线图" table is one milestone of the *one* product version
    line, and the product version itself has exactly one source
    (`[workspace.package].version` in `Cargo.toml`, published to the surfaces
    as `infiltrator_contract::ProductVersion`).

    A board task's `[release:]` field says which milestone of that ladder the
    task belongs to. A value outside the ladder would be a *second* version
    system - a parallel numbering that no milestone row explains and that no
    release can ever satisfy. So the ladder is the only acceptable source of
    release values.
    """
    roadmap = root / ROADMAP
    if not roadmap.is_file():
        return set()
    return set(ROADMAP_ROW.findall(roadmap.read_text(encoding="utf-8")))


def problems(root: pathlib.Path = ROOT) -> list[str]:
    findings: list[str] = []
    contract = root / CONTRACT_DOC
    if not contract.is_file():
        findings.append(f"missing governance contract: {CONTRACT_DOC}")
    else:
        contract_text = contract.read_text(encoding="utf-8")
        for required in (
            ".private/",
            "[release:",
            "[surface:",
            "[class:",
            "[fix-by:",
            "[arch: yes|no]",
            "[arch-by:",
            "旧文件应在同一批次删除",
        ):
            if required not in contract_text:
                findings.append(f"{CONTRACT_DOC} is missing contract phrase {required!r}")
    doc_map = root / DOC_MAP
    if not doc_map.is_file() or CONTRACT_DOC.name not in doc_map.read_text(encoding="utf-8"):
        findings.append(f"{DOC_MAP} must register {CONTRACT_DOC.name}")
    ladder = roadmap_versions(root)
    if not ladder:
        findings.append(f"{ROADMAP} publishes no milestone version ladder")
    seen: dict[str, pathlib.Path] = {}
    for board_relative in BOARDS:
        board = root / board_relative
        if not board.is_file():
            findings.append(f"missing TODO board: {board_relative}")
            continue
        for task in task_lines(board):
            prior = seen.get(task.task_id)
            if prior is not None:
                findings.append(
                    f"{task.task_id} is declared on both "
                    f"{prior.relative_to(root)} and {task.path.relative_to(root)}"
                )
            seen[task.task_id] = task.path
            values = fields(task.text)
            location = f"{task.path.relative_to(root)}:{task.line}"
            duplicates = duplicate_fields(task.text)
            if duplicates:
                findings.append(f"{location} {task.task_id} repeats fields {duplicates}")
            missing = {"release", "surface", "class"} - values.keys()
            if missing:
                findings.append(f"{location} {task.task_id} is missing fields {sorted(missing)}")
                continue
            if not VERSION.fullmatch(values["release"]):
                findings.append(f"{location} {task.task_id} has invalid release {values['release']!r}")
            elif ladder and values["release"] not in ladder:
                findings.append(
                    f"{location} {task.task_id} release {values['release']!r} is not a "
                    f"milestone of the roadmap ladder; the project has one version "
                    f"system only"
                )
            if values["surface"] not in SURFACES:
                findings.append(f"{location} {task.task_id} has invalid surface {values['surface']!r}")
            if values["class"] not in CLASSES:
                findings.append(f"{location} {task.task_id} has invalid class {values['class']!r}")
            if values["class"] == "bug":
                if "fix-by" not in values or not VERSION.fullmatch(values["fix-by"]):
                    findings.append(f"{location} {task.task_id} bug needs a versioned [fix-by: ...]")
                else:
                    window = expected_fix_window(values["release"])
                    if window is not None and values["fix-by"] != window[0]:
                        findings.append(
                            f"{location} {task.task_id} bug must be fixed by the next version {window[0]}"
                        )
                if values.get("arch") not in ARCH_RISKS:
                    findings.append(f"{location} {task.task_id} bug needs [arch: yes|no]")
                elif values["arch"] == "yes":
                    if "arch-by" not in values or not VERSION.fullmatch(values["arch-by"]):
                        findings.append(
                            f"{location} {task.task_id} architecture-risk bug needs [arch-by: ...]"
                        )
                    else:
                        window = expected_fix_window(values["release"])
                        if window is not None and not within_architecture_window(
                            values["release"], values["arch-by"]
                        ):
                            findings.append(
                                f"{location} {task.task_id} architecture risk must close no later than {window[1]}"
                            )
                elif "arch-by" in values:
                    findings.append(
                        f"{location} {task.task_id} [arch: no] must not declare [arch-by]"
                    )
            elif "arch" in values:
                findings.append(
                    f"{location} {task.task_id} only bug tasks may declare [arch: yes|no]"
                )
            if values["class"] == "architecture":
                if "arch-by" not in values or not VERSION.fullmatch(values["arch-by"]):
                    findings.append(f"{location} {task.task_id} architecture task needs [arch-by: ...]")
                else:
                    window = expected_fix_window(values["release"])
                    if window is not None and not within_architecture_window(
                        values["release"], values["arch-by"]
                    ):
                        findings.append(
                            f"{location} {task.task_id} architecture task must close no later than {window[1]}"
                        )
            elif values["class"] not in {"bug", "architecture"} and "arch-by" in values:
                findings.append(
                    f"{location} {task.task_id} only bug or architecture tasks may declare [arch-by]"
                )
    private = root / ".private"
    if private.is_dir():
        for path in private.rglob("*"):
            if path.is_file() and path.suffix.lower() in {".md", ".markdown", ".rst", ".txt"}:
                findings.append(f"{path.relative_to(root)} is private prose and must move to a governed document entry")
    for path in root.rglob("*.md"):
        relative = path.relative_to(root)
        if any(part in SKIP_DOC_PARTS or part.startswith(".") for part in relative.parts[:-1]):
            continue
        if OBSOLETE_DOC.search(path.stem):
            findings.append(f"{relative} is an obsolete document outside the archive and must be deleted")
    return findings


class GovernanceFixture(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.temporary.name)
        for relative in BOARDS:
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("# board\n", encoding="utf-8")
        contract = self.root / CONTRACT_DOC
        contract.parent.mkdir(parents=True, exist_ok=True)
        contract.write_text(
            ".private/ [release: [surface: [class: [fix-by: [arch: yes|no] "
            "[arch-by: 旧文件应在同一批次删除\n",
            encoding="utf-8",
        )
        (self.root / DOC_MAP).write_text(
            f"[governance]({CONTRACT_DOC.name})\n",
            encoding="utf-8",
        )
        (self.root / ROADMAP).write_text(
            "# roadmap\n\n"
            "| 里程碑 | 主题 |\n"
            "| --- | --- |\n"
            "| **0.70** | 下个大版本发布收口组 |\n"
            "| **0.71** | Windows NSIS 与 WiX 安装器打包 |\n"
            "| **1.0.0** | 潜伏者 Lurker 首次公开发布 |\n",
            encoding="utf-8",
        )

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def now(self, body: str) -> None:
        (self.root / BOARDS[0]).write_text("# 现在佛\n\n" + body, encoding="utf-8")

    def test_fields_and_version_windows_parse(self) -> None:
        self.assertEqual(
            fields("x [release: 0.70] [surface: core] [class: bug] [fix-by: 0.71] [arch: no]"),
            {
                "release": "0.70",
                "surface": "core",
                "class": "bug",
                "fix-by": "0.71",
                "arch": "no",
            },
        )
        self.assertTrue(VERSION.fullmatch("1.0.0-rc.1"))
        self.assertFalse(VERSION.fullmatch("next"))
        self.assertEqual(expected_fix_window("0.70"), ("0.71", "0.73"))
        self.assertEqual(expected_fix_window("1.0.0"), ("1.1.0", "1.3.0"))
        self.assertTrue(within_architecture_window("0.70", "0.72"))
        self.assertTrue(within_architecture_window("0.70", "0.73"))
        self.assertFalse(within_architecture_window("0.70", "0.74"))

    def test_a_governed_feature_passes(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [class: feature] |\n")
        self.assertEqual(problems(self.root), [])

    def test_missing_metadata_is_rejected(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - |\n")
        self.assertTrue(any("missing fields" in issue for issue in problems(self.root)))

    def test_a_bug_has_one_and_three_version_windows(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [class: bug] [fix-by: 0.72] [arch: yes] [arch-by: 0.73] |\n")
        findings = problems(self.root)
        self.assertTrue(any("next version 0.71" in issue for issue in findings), findings)
        self.assertFalse(any("architecture risk must close" in issue for issue in findings), findings)

    def test_an_architecture_risk_needs_the_third_version(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [class: bug] [fix-by: 0.71] [arch: yes] [arch-by: 0.74] |\n")
        findings = problems(self.root)
        self.assertTrue(any("architecture risk must close no later than 0.73" in issue for issue in findings), findings)

    def test_non_bugs_cannot_claim_architecture_risk_metadata(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [class: feature] [arch: yes] [arch-by: 0.73] |\n")
        findings = problems(self.root)
        self.assertTrue(any("only bug tasks" in issue for issue in findings), findings)
        self.assertTrue(any("only bug or architecture" in issue for issue in findings), findings)

    def test_duplicate_task_ids_are_rejected(self) -> None:
        row = "| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [class: feature] |\n"
        self.now(row)
        (self.root / BOARDS[1]).write_text(row, encoding="utf-8")
        self.assertTrue(any("declared on both" in issue for issue in problems(self.root)))

    def test_duplicate_metadata_fields_are_rejected(self) -> None:
        self.now("| `CORE-001` | `Planned` | 2 | owner | - [release: 0.70] [surface: core] [surface: bevy] [class: feature] |\n")
        self.assertTrue(any("repeats fields ['surface']" in issue for issue in problems(self.root)))

    def test_private_prose_and_old_documents_are_rejected(self) -> None:
        private = self.root / ".private/note.md"
        private.parent.mkdir()
        private.write_text("hidden source of truth\n", encoding="utf-8")
        old = self.root / "docs/GUIDE_OLD.md"
        old.parent.mkdir(exist_ok=True)
        old.write_text("# stale\n", encoding="utf-8")
        findings = problems(self.root)
        self.assertTrue(any("private prose" in issue for issue in findings), findings)
        self.assertTrue(any("obsolete document" in issue for issue in findings), findings)

    def test_the_contract_must_stay_registered(self) -> None:
        (self.root / DOC_MAP).write_text("# map\n", encoding="utf-8")
        self.assertTrue(any("must register" in issue for issue in problems(self.root)))

    def test_a_release_outside_the_roadmap_ladder_is_rejected(self) -> None:
        self.now(
            "| `CORE-001` | `Planned` | 2 | owner | - "
            "[release: 0.70.1] [surface: core] [class: feature] |\n"
        )
        findings = problems(self.root)
        self.assertTrue(
            any("not a milestone of the roadmap ladder" in issue for issue in findings),
            findings,
        )

    def test_a_release_on_the_roadmap_ladder_passes(self) -> None:
        self.now(
            "| `CORE-001` | `Planned` | 2 | owner | - "
            "[release: 0.71] [surface: core] [class: feature] |\n"
        )
        self.assertEqual(problems(self.root), [])


def self_test() -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(GovernanceFixture)
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    return 0 if result.wasSuccessful() else 1


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("enforce", "report"), default="enforce")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    findings = problems()
    for finding in findings:
        print(f"VIOLATION: {finding}", file=sys.stderr)
    print(f"todo governance: findings={len(findings)}")
    return 1 if findings and args.mode == "enforce" else 0


if __name__ == "__main__":
    raise SystemExit(main())
