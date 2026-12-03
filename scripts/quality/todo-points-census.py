#!/usr/bin/env python3
"""Recount the four task boards and refuse a stale points ledger.

`TODO.md` renders a points table that claims how many tasks and points sit on
each board. Until now nothing recomputed it, so the numbers could drift away
from the boards for whole batches. They did: batch 277 recorded "51 tasks /
150 pt" for the now-board, which was neither the row count (48 rows / 156 pt)
nor the open count (37 / 133), because seven items were written only as
multi-line detail bullets whose points lived in prose, and one point total had
been subtracted wrongly and then subtracted again on the next batch.

This guard makes the ledger a *derived* fact:

* a board row is `| \\`ID\\` | state... | points | ...` and must declare its
  points in the third cell;
* a detail bullet is `- \\`ID\\` **title (N pt / \\`State\\`)` and must declare
  both points and state in its first line — a block whose points only appear
  three paragraphs later is invisible to every reader, human or machine;
* a bullet that declares a typed state but no points is an error, because it
  claims to be a task while hiding its size; a bullet with neither is prose
  and is ignored;
* a bullet naming an id that already lives on another board or in the archive
  is a pointer, not a second copy of the task;
* the blocked/future boards use `- [ ] ID ... [points: N]`;
* every id appears on exactly one board;
* `TODO.md`'s points table, its joint denominator and its delivery rate must
  equal what the boards actually say.

`--report` prints the census without failing, which is what a batch author
needs while editing; `--mode enforce` is the gate.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
TODO = pathlib.Path("TODO.md")
NOW = pathlib.Path("todos/CODE_TODO.md")
PAST = pathlib.Path("todos/CODE_TODO_PAST.md")
BLOCKED = pathlib.Path("todos/CODE_TODO_BLOCKED.md")
FUTURE = pathlib.Path("todos/CODE_TODO_FUTURE.md")

ID = r"[A-Z][A-Za-z0-9._\-]*"
TABLE_ROW = re.compile(r"^\|\s*`(" + ID + r")`\s*\|")
DETAIL_BULLET = re.compile(r"^(?:- )?(?:\*\*)?`(" + ID + r")`(?:\*\*)? ")
POINTS = re.compile(r"(\d+)\s*pt\b")
STATE = re.compile(r"`(Integrated|InProgress|Ready|Planned|Blocked)`")
CHECKBOX = re.compile(r"^- \[[ x]\] (" + ID + r") .*?\[points:\s*(\d+)\]")
LEDGER_ROW = re.compile(r"^\|\s*(现在佛|过去佛|斗战胜佛|未来佛)\s*\|\s*(\d+)\s*\|\s*([\d,]+)\s*\|")
JOINT_ROW = re.compile(r"^\|\s*\*\*未办结联合分母\*\*\s*\|\s*\*\*(\d+)\*\*\s*\|\s*\*\*([\d,]+)\*\*\s*\|")
RATE_LINE = re.compile(r"严格交付率[:：]\s*([\d,]+)\s*/\s*([\d,]+)\s*=\s*([\d.]+)%")
ARCHIVE_HEADING = re.compile(r"^### 已归档交付原子条目.*?累计\s*(\d+)\s*条\s*/\s*([\d,]+)\s*pt", re.M)
STRUCTURE_GATE = pathlib.Path("scripts/quality/check-structure.sh")
SELF = "todo-points-census.py"
ARCHIVE_ROW = re.compile(r"^\|\s*`(" + ID + r")`[^|]*\|", re.M)
# A rules bullet such as "- `Integrated` means the implementation landed" uses
# the same shape as a task bullet; state words are never task ids.
RESERVED_IDS = frozenset({"Integrated", "InProgress", "Ready", "Planned", "Blocked"})


def _int(text: str) -> int:
    return int(text.replace(",", ""))


def archived_ids(todo_text: str) -> set[str]:
    heading = todo_text.find("### 已归档交付原子条目")
    if heading < 0:
        return set()
    return set(ARCHIVE_ROW.findall(todo_text[heading:]))


def census_board(
    text: str, foreign_ids: set[str] | frozenset[str] = frozenset()
) -> tuple[dict[str, tuple[int, str]], list[str]]:
    """Return id -> (points, state) plus the ids that declare no points."""
    found: dict[str, tuple[int, str]] = {}
    undeclared: list[str] = []
    lines = text.splitlines()
    for line in lines:
        match = TABLE_ROW.match(line)
        if not match:
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) < 3 or not re.fullmatch(r"\d+", cells[2]):
            undeclared.append(match.group(1))
            continue
        state = STATE.search(cells[1])
        found.setdefault(match.group(1), (int(cells[2]), state.group(1) if state else "?"))
    for line in lines:
        match = DETAIL_BULLET.match(line)
        if not match or match.group(1) in found:
            continue
        if match.group(1) in RESERVED_IDS:
            continue
        points = POINTS.search(line)
        state = STATE.search(line)
        if match.group(1) in foreign_ids:
            continue
        if points is None:
            # Prose mentions an id without claiming to be its task; only a line
            # that also claims a typed state is pretending to be one.
            if state is not None:
                undeclared.append(match.group(1))
            continue
        if state is None:
            undeclared.append(match.group(1))
            continue
        found[match.group(1)] = (int(points.group(1)), state.group(1) if state else "?")
    return found, undeclared


def census_checkbox_board(text: str) -> dict[str, tuple[int, str]]:
    found: dict[str, tuple[int, str]] = {}
    for line in text.splitlines():
        match = CHECKBOX.match(line)
        if match:
            found[match.group(1)] = (int(match.group(2)), "Blocked")
    return found


def census_all(
    root: pathlib.Path = ROOT,
) -> tuple[dict[str, dict[str, tuple[int, str]]], dict[str, list[str]]]:
    todo_text = (root / TODO).read_text(encoding="utf-8")
    archive = archived_ids(todo_text)
    past, past_undeclared = census_board((root / PAST).read_text(encoding="utf-8"))
    blocked = census_checkbox_board((root / BLOCKED).read_text(encoding="utf-8"))
    future = census_checkbox_board((root / FUTURE).read_text(encoding="utf-8"))
    foreign = archive | set(past) | set(blocked) | set(future)
    now, now_undeclared = census_board(
        (root / NOW).read_text(encoding="utf-8"), foreign
    )
    boards = {
        "现在佛": now,
        "过去佛": past,
        "斗战胜佛": blocked,
        "未来佛": future,
    }
    return boards, {"现在佛": now_undeclared, "过去佛": past_undeclared}


def points_table(text: str) -> tuple[dict[str, tuple[int, int]], tuple[int, int] | None]:
    boards: dict[str, tuple[int, int]] = {}
    joint: tuple[int, int] | None = None
    for line in text.splitlines():
        match = LEDGER_ROW.match(line)
        if match:
            boards[match.group(1)] = (int(match.group(2)), _int(match.group(3)))
            continue
        match = JOINT_ROW.match(line)
        if match:
            joint = (int(match.group(1)), _int(match.group(2)))
    return boards, joint


def problems_for(boards: dict[str, dict[str, tuple[int, str]]], todo_text: str) -> list[str]:
    problems: list[str] = []

    owner: dict[str, str] = {}
    for name, items in boards.items():
        for task_id in items:
            if task_id in owner:
                problems.append(f"`{task_id}` is on both {owner[task_id]} and {name}")
            else:
                owner[task_id] = name
        for task_id, (_, state) in items.items():
            if state == "?":
                problems.append(f"`{task_id}` on {name} declares no typed state")

    counts = {name: (len(items), sum(points for points, _ in items.values())) for name, items in boards.items()}
    declared, joint = points_table(todo_text)

    for name, (task_count, point_total) in counts.items():
        if name not in declared:
            problems.append(f"TODO.md points table has no row for {name}")
            continue
        if declared[name] != (task_count, point_total):
            problems.append(
                f"TODO.md says {name} {declared[name][0]} tasks / {declared[name][1]} pt, "
                f"the board says {task_count} / {point_total}"
            )

    expected_joint = (sum(c for c, _ in counts.values()), sum(p for _, p in counts.values()))
    if joint is None:
        problems.append("TODO.md has no joint denominator row")
    elif joint != expected_joint:
        problems.append(
            f"TODO.md says the joint denominator is {joint[0]} tasks / {joint[1]} pt, "
            f"the boards add up to {expected_joint[0]} / {expected_joint[1]}"
        )

    heading = ARCHIVE_HEADING.search(todo_text)
    rate = RATE_LINE.search(todo_text)
    if heading is None:
        problems.append("TODO.md has no archived-points heading")
    elif rate is None:
        problems.append("TODO.md states no delivery rate")
    else:
        archived = _int(heading.group(2))
        numerator, denominator, percent = _int(rate.group(1)), _int(rate.group(2)), float(rate.group(3))
        if numerator != archived:
            problems.append(f"delivery rate numerator {numerator} is not the archived total {archived}")
        expected_denominator = archived + expected_joint[1]
        if denominator != expected_denominator:
            problems.append(
                f"delivery rate denominator {denominator} is not archived + open = {expected_denominator}"
            )
        expected_percent = round(archived * 100.0 / expected_denominator, 1)
        if abs(percent - expected_percent) > 0.05:
            problems.append(f"delivery rate says {percent}%, archived/open gives {expected_percent}%")

    return problems


def gate_leg_problems(root: pathlib.Path = ROOT) -> list[str]:
    """A standard that only a batch author can run is not a gate."""
    gate = (root / STRUCTURE_GATE).read_text(encoding="utf-8")
    legs = [line.strip() for line in gate.splitlines() if line.strip().startswith("gate ")]
    problems = []
    for required in (f"--self-test", f"--mode enforce"):
        if not any(SELF in leg and leg.endswith(required) for leg in legs):
            problems.append(f"{STRUCTURE_GATE}: no `{SELF} {required}` leg")
    return problems


def report(boards: dict[str, dict[str, tuple[int, str]]]) -> str:
    lines = []
    for name, items in boards.items():
        integrated = {k: v for k, v in items.items() if v[1] == "Integrated"}
        lines.append(
            f"{name}: {len(items)} tasks / {sum(p for p, _ in items.values())} pt "
            f"(Integrated {len(integrated)} / {sum(p for p, _ in integrated.values())} pt)"
        )
    return "\n".join(lines)


class TestCensus(unittest.TestCase):
    def test_table_row_and_detail_bullet_are_both_counted(self):
        text = (
            "| ID | state | points | owner |\n"
            "| --- | --- | ---: | --- |\n"
            "| `AAA-001` | `Planned` / P1 | 3 | x |\n"
            "- `BBB-002` **title（2 pt / `InProgress`）**：detail\n"
        )
        found, undeclared = census_board(text)
        self.assertEqual(found["AAA-001"], (3, "Planned"))
        self.assertEqual(found["BBB-002"], (2, "InProgress"))
        self.assertEqual(undeclared, [])

    def test_detail_bullet_without_points_is_reported_not_guessed(self):
        found, undeclared = census_board(
            "- `CCC-003` **title（`Planned`）**：points only in prose below\n"
        )
        self.assertEqual(found, {})
        self.assertEqual(undeclared, ["CCC-003"])

    def test_prose_bullet_without_state_is_not_a_task(self):
        found, undeclared = census_board(
            "- `ShellChromeFacts` is the typed owner the shell publishes.\n"
        )
        self.assertEqual(found, {})
        self.assertEqual(undeclared, [])

    def test_pointer_to_another_board_is_not_counted_twice(self):
        found, undeclared = census_board(
            "- `MOVED-001` **moved to the past board（`Integrated`）**：see there\n",
            {"MOVED-001"},
        )
        self.assertEqual(found, {})
        self.assertEqual(undeclared, [])

    def test_a_row_counts_once_even_if_a_bullet_repeats_it(self):
        text = (
            "| `AAA-001` | `Planned` | 3 | x |\n"
            "- `AAA-001` **same item（3 pt / `Planned`）**\n"
        )
        found, _ = census_board(text)
        self.assertEqual(len(found), 1)

    def test_stale_points_table_is_rejected(self):
        boards = {"现在佛": {"A-1": (3, "Planned")}}
        todo = (
            "| 现在佛 | 9 | 99 |\n"
            "| **未办结联合分母** | **1** | **3** |\n"
            "### 已归档交付原子条目（明细 1 条 / 7 pt；累计 1 条 / 7 pt）\n"
            "- **严格交付率：7 / 10 = 70.0%**\n"
        )
        problems = problems_for(boards, todo)
        self.assertTrue(any("says 现在佛 9 tasks" in problem for problem in problems))

    def test_matching_ledger_has_no_problems(self):
        boards = {"现在佛": {"A-1": (3, "Planned")}}
        todo = (
            "| 现在佛 | 1 | 3 |\n"
            "| **未办结联合分母** | **1** | **3** |\n"
            "### 已归档交付原子条目（明细 1 条 / 7 pt；累计 1 条 / 7 pt）\n"
            "- **严格交付率：7 / 10 = 70.0%**\n"
        )
        self.assertEqual(problems_for(boards, todo), [])

    def test_duplicate_id_across_boards_is_rejected(self):
        boards = {
            "现在佛": {"A-1": (3, "Planned")},
            "过去佛": {"A-1": (3, "Integrated")},
        }
        problems = problems_for(boards, "")
        self.assertTrue(any("on both" in problem for problem in problems))

    def test_the_census_must_be_a_gate_leg(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / STRUCTURE_GATE).parent.mkdir(parents=True)
            (root / STRUCTURE_GATE).write_text(
                "gate python3 scripts/quality/todo-points-census.py --self-test\n",
                encoding="utf-8",
            )
            self.assertEqual(
                gate_leg_problems(root),
                [f"{STRUCTURE_GATE}: no `{SELF} --mode enforce` leg"],
            )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=["report", "enforce"], default="report")
    parser.add_argument("--self-test", action="store_true")
    args, unknown = parser.parse_known_args()
    if args.self_test:
        sys.argv = [sys.argv[0]] + unknown
        unittest.main()
        return 0

    boards, undeclared_by_board = census_all()
    print(report(boards))
    for board, task_ids in undeclared_by_board.items():
        for task_id in task_ids:
            print(f"{board}: `{task_id}` claims a state but declares no points")
    problems = problems_for(boards, (ROOT / TODO).read_text(encoding="utf-8"))
    problems.extend(gate_leg_problems())
    for problem in problems:
        print(f"census: {problem}")
    print(f"todo points census: findings={len(problems)}")
    if args.mode == "enforce" and problems:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
