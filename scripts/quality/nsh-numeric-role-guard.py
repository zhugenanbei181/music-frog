#!/usr/bin/env python3
"""NSH-008: a numeric readout asks for a numeric role, never a hand-picked size.

Digits in a live column must keep one width or the column jumps as values
change; they must also share one baseline or two numbers on one row sit at
different heights. NSH used to ask for both by hand at every call site - a
`text(...)`, a size chosen on the spot, then `.tabular_nums()` bolted on - so
eleven sites could pick eleven sizes and the same role could land on two
baselines. Slint instead publishes named roles (`numericDense` 22/400,
`numericSmall` 13/400) and every numeric read site asks for a role: the role is
the structural guarantee that same-role values share a baseline.

The one owner of the role vocabulary is
`infiltrator_contract::design_resources::TextRole`, resolved to pixels by
`typeface(role).size_px`; this surface reaches it through
`crate::components::ui::role_size(role)`. This guard reads that contract so a
new numeric role is picked up automatically, and it never keeps its own copy
of a size.

Three rules keep the shape:

* **a role, not a size** - a text that asks for tabular figures must name its
  size through a `TextRole`, never a raw `px(...)` and never the default size
  (a size that is a role-valued identifier counts as a role: the helper's
  callers are judged at their own call sites);
* **a numeric role, not any role** - the named role must resolve to the
  monospaced (numeric) family in the contract's typeface table: a proportional
  face has no tabular figures, so `.tabular_nums()` there is a no-op and the
  column still shifts;
* **the shared helpers are held to it too** - a call of a numeric primitive
  that takes a role (`numeric_action_label`) must pass a numeric role.

Sites already violating the rules in the tree are listed with their reason in
`ACCEPTED_SITES`: a new site fails, and an entry that no longer matches is
reported so the list can only shrink.

Usage:
    python3 scripts/quality/nsh-numeric-role-guard.py [--mode report|enforce]
    python3 scripts/quality/nsh-numeric-role-guard.py --self-test
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import unittest
import unittest.mock
from rust_syntax import mask_comments, mask_test_items

ROOT = pathlib.Path(__file__).resolve().parents[2]
NSH = ROOT / "crates/infiltrator-nsh/src"
CONTRACT = ROOT / "crates/infiltrator-contract/src/design_resources.rs"

# Existing sites that still hand-pick a size or a proportional role at a
# numeric readout, anchored by (file, function, the detail the rule reports).
# Each one is real debt: the digits there are not guaranteed a shared baseline.
# An entry must be deleted when its site is migrated; the guard reports it when
# it no longer matches.
ACCEPTED_SITES: dict[tuple[str, str, str], str] = {
    ("crates/infiltrator-nsh/src/pages/connections.rs", "connection_row", "numeric_action_label passes TextRole::Micro, not a numeric role"): (
        "the connection throughput figures ask for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/connections.rs", "connections", "numeric_action_label passes TextRole::Micro, not a numeric role"): (
        "the connection throughput figures ask for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/overview_cards.rs", "metrics_body", "TextRole::Micro is not a numeric role"): (
        "the memory and cpu readouts ask for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/overview_dashboard.rs", "hero_facts", "TextRole::Display is not a numeric role"): (
        "the hero egress figure asks for a proportional role; migrate to a numeric role"
    ),
    ("crates/infiltrator-nsh/src/pages/overview_dashboard.rs", "probe_controls", "TextRole::BodyLarge is not a numeric role"): (
        "the probe figure asks for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/profile_row.rs", "fact_row", "numeric_action_label passes TextRole::Micro, not a numeric role"): (
        "the profile throughput figures ask for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/proxies_list.rs", "member_row", "TextRole::Micro is not a numeric role"): (
        "the latency figure asks for a proportional role; migrate to NumericSmall"
    ),
    ("crates/infiltrator-nsh/src/pages/runtime.rs", "runtime", "the figures name no TextRole (they render at the default size)"): (
        "a runtime fact renders figures at the default size; name a numeric role"
    ),
    ("crates/infiltrator-nsh/src/pages/traffic.rs", "rate_card", "TextRole::BodyLarge is not a numeric role"): (
        "the live rate asks for a proportional role; migrate to NumericLarge"
    ),
}

# A text node, whose chain may ask for tabular figures.
TEXT_CALL = re.compile(r"(?<![\w:.])text\s*\(")
# The digit style this guard owns.
TABULAR = re.compile(r"\.tabular_nums\s*\(\s*\)")
# The size a text names.
TEXT_SIZE = re.compile(r"\.text_size\s*\(")
# A role named in a size expression.
ROLE_LITERAL = re.compile(r"TextRole::(\w+)")
# A size that asks the shared owner to resolve a role to pixels.
ROLE_SIZE_CALL = re.compile(r"(?:[A-Za-z_][\w]*::)*role_size\s*\(\s*[^()]*\)")
# The shared helpers that render numeric content.
NUMERIC_HELPERS = {"numeric_action_label": 1}
# The function a site sits in.
FUNCTION = re.compile(r"(?<![\w])(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z_][\w]*)\s*\(")
# One arm of the contract's typeface table.
TYPEFACE_ARM = re.compile(
    r"TextRole::(\w+)\s*=>\s*TypefaceSpec\s*\{\s*face:\s*FontFaceToken::(\w+)\(", re.S
)


def read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8")


def production(source: str) -> str:
    """Only production code: no comments, no test-gated items."""
    return mask_test_items(mask_comments(source))


def match_paren(source: str, opening: int) -> int:
    """Index of the `)` that closes the `(` at `opening`."""
    depth = 0
    index = opening
    while index < len(source):
        char = source[index]
        if char == '"':
            index += 1
            while index < len(source) and source[index] != '"':
                if source[index] == "\\":
                    index += 1
                index += 1
        elif char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth == 0:
                return index
        index += 1
    return -1


def chained_block(source: str, start: int, base: str) -> str:
    """The `base(...)` call at `start` with every chained builder call."""
    opening = source.index("(", start)
    closing = match_paren(source, opening)
    if closing < 0:
        return ""
    end = closing + 1
    while True:
        chained = re.match(r"\s*\.\s*(\w+)\s*\(", source[end:])
        if not chained:
            break
        nested_open = end + chained.end() - 1
        nested_close = match_paren(source, nested_open)
        if nested_close < 0:
            break
        end = nested_close + 1
    return source[start:end]


def enclosing_function(source: str, position: int) -> str:
    name = "<file scope>"
    for match in FUNCTION.finditer(source, 0, position):
        name = match.group(1)
    return name


def numeric_roles(contract: pathlib.Path = CONTRACT) -> set[str]:
    """The roles of the contract whose face is the monospaced numeric family."""
    source = read(contract)
    return {
        role
        for role, family in TYPEFACE_ARM.findall(source)
        if family == "mono"
    }


def all_roles(contract: pathlib.Path = CONTRACT) -> set[str]:
    return set(re.findall(r"TextRole::(\w+)", read(contract)))


def size_findings(block: str, numeric: set[str]) -> list[str]:
    """Every rule one text chain with tabular figures breaks.

    A size that names a role - a `TextRole::X` literal, a role-valued
    identifier, or `ui::role_size(...)` of either - is a role; the numeric
    half of the rule is then judged where that role is chosen (a literal
    here, or the call site of a helper that takes the role as an argument).
    Anything else is a hand-picked size.
    """
    size = TEXT_SIZE.search(block)
    if size is None:
        return ["the figures name no TextRole (they render at the default size)"]
    opening = block.index("(", size.end() - 1)
    closing = match_paren(block, opening)
    argument = block[opening + 1 : closing].strip() if closing > 0 else ""
    if not argument:
        return ["the figures name no TextRole (they render at the default size)"]
    roles = ROLE_LITERAL.findall(argument)
    if roles:
        return [
            f"TextRole::{role} is not a numeric role"
            for role in sorted(set(roles))
            if role not in numeric
        ]
    if ROLE_SIZE_CALL.fullmatch(argument) or re.fullmatch(r"[a-z_][\w]*", argument):
        return []
    return ["the size is not a TextRole (a hand-picked size at a numeric readout)"]


def text_sites(source: str) -> list[tuple[int, int, str]]:
    """(line, position, block) for every text node with tabular figures."""
    sites = []
    for match in TEXT_CALL.finditer(source):
        block = chained_block(source, match.start(), "text")
        if TABULAR.search(block):
            sites.append((source.count("\n", 0, match.start()) + 1, match.start(), block))
    return sites


def helper_sites(source: str) -> list[tuple[int, int, str, list[str]]]:
    """(line, position, helper, role literals) for every numeric primitive call."""
    sites = []
    for helper in NUMERIC_HELPERS:
        for match in re.finditer(
            r"(?<![\w:.])(?:ui_widgets::)?" + helper + r"\s*\(", source
        ):
            opening = source.index("(", match.end() - 1)
            closing = match_paren(source, opening)
            if closing < 0:
                continue
            arguments = source[opening + 1 : closing].split(",")
            index = NUMERIC_HELPERS[helper]
            if index >= len(arguments):
                continue
            roles = ROLE_LITERAL.findall(arguments[index])
            if roles:
                sites.append(
                    (
                        source.count("\n", 0, match.start()) + 1,
                        match.start(),
                        helper,
                        roles,
                    )
                )
    return sites


def production_files() -> list[pathlib.Path]:
    files = []
    for path in sorted(NSH.rglob("*.rs")):
        stem = path.stem
        if stem.endswith(("_tests", "_test")) or "tests" in path.parts or stem.startswith("test_"):
            continue
        files.append(path)
    return files


def findings_in_source(
    relative: str,
    source: str,
    numeric: set[str],
) -> list[tuple[str, str, str, str]]:
    """(file, function, detail, line) for every rule one file breaks."""
    found: list[tuple[str, str, str, str]] = []
    for line, position, block in text_sites(source):
        function = enclosing_function(source, position)
        for detail in size_findings(block, numeric):
            found.append((relative, function, detail, str(line)))
    for line, position, helper, roles in helper_sites(source):
        function = enclosing_function(source, position)
        for role in sorted(set(roles)):
            if role not in numeric:
                found.append(
                    (
                        relative,
                        function,
                        f"{helper} passes TextRole::{role}, not a numeric role",
                        str(line),
                    )
                )
    return found


def findings(
    files: list[pathlib.Path] | None = None,
    numeric: set[str] | None = None,
) -> list[tuple[str, str, str, str]]:
    """(file, function, detail, line) for every site that breaks a rule."""
    files = production_files() if files is None else files
    numeric = numeric_roles() if numeric is None else numeric
    found: list[tuple[str, str, str, str]] = []
    for path in files:
        relative = path.relative_to(ROOT).as_posix()
        found += findings_in_source(relative, production(read(path)), numeric)
    return found


def violations(
    files: list[pathlib.Path] | None = None,
    numeric: set[str] | None = None,
    accepted: dict[tuple[str, str, str], str] | None = None,
) -> list[str]:
    """Every unaccepted numeric-readout finding."""
    accepted = ACCEPTED_SITES if accepted is None else accepted
    found = []
    for relative, function, detail, line in findings(files, numeric):
        if (relative, function, detail) in accepted:
            continue
        found.append(
            f"{relative}:{line} in {function}(): {detail}; "
            "ask for a numeric TextRole through ui::role_size"
        )
    return found


def stale_inventory(
    files: list[pathlib.Path] | None = None,
    numeric: set[str] | None = None,
) -> list[str]:
    """Accepted entries that no longer match: the list may only shrink."""
    live = {
        (relative, function, detail)
        for relative, function, detail, _line in findings(files, numeric)
    }
    return [
        f"ACCEPTED_SITES entry {entry[0]} in {entry[1]}(): {entry[2]} no longer "
        "matches; delete it so the list keeps shrinking"
        for entry in sorted(ACCEPTED_SITES)
        if entry not in live
    ]


class GuardSelfTest(unittest.TestCase):
    def test_the_contract_publishes_a_numeric_family(self) -> None:
        numeric = numeric_roles()
        self.assertTrue({"NumericLarge", "NumericDense", "NumericSmall"} <= numeric, numeric)
        self.assertIn("Mono", numeric)
        self.assertNotIn("Micro", numeric)
        self.assertNotIn("BodyLarge", numeric)

    def test_a_numeric_role_passes(self) -> None:
        block = (
            'text(value).text_size(ui::role_size(TextRole::NumericDense))'
            ".tabular_nums()"
        )
        self.assertEqual(size_findings(block, numeric_roles()), [])

    def test_a_hand_picked_size_is_caught(self) -> None:
        block = "text(value).text_size(px(13.0)).tabular_nums()"
        found = size_findings(block, numeric_roles())
        self.assertTrue(any("hand-picked size" in item for item in found), found)

    def test_a_default_size_is_caught(self) -> None:
        block = "text(value).font_weight(FontWeight::SEMIBOLD).tabular_nums()"
        found = size_findings(block, numeric_roles())
        self.assertTrue(any("default size" in item for item in found), found)

    def test_a_proportional_role_is_caught(self) -> None:
        block = "text(value).text_size(ui::role_size(TextRole::Micro)).tabular_nums()"
        found = size_findings(block, numeric_roles())
        self.assertTrue(any("not a numeric role" in item for item in found), found)

    def test_a_numeric_helper_with_a_proportional_role_is_caught(self) -> None:
        source = (
            "fn row() {\n"
            "    ui_widgets::numeric_action_label(\n"
            "        IconSemantic::Activity,\n"
            "        TextRole::Micro,\n"
            "        || theme().muted_foreground,\n"
            "        move || latency.clone(),\n"
            "    );\n"
            "}\n"
        )
        found = findings_in_source("planted.rs", source, numeric_roles())
        self.assertTrue(
            any(
                "numeric_action_label passes TextRole::Micro" in detail
                for _file, _function, detail, _line in found
            ),
            found,
        )

    def test_a_numeric_helper_with_a_numeric_role_passes(self) -> None:
        source = (
            "fn row() {\n"
            "    ui_widgets::numeric_action_label(\n"
            "        IconSemantic::Activity,\n"
            "        TextRole::NumericSmall,\n"
            "        || theme().muted_foreground,\n"
            "        move || latency.clone(),\n"
            "    );\n"
            "}\n"
        )
        self.assertEqual(findings_in_source("planted.rs", source, numeric_roles()), [])

    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(violations(), [])

    def test_a_stale_inventory_entry_is_reported(self) -> None:
        with unittest.mock.patch.object(
            GuardSelfTest, "test_live_tree_is_clean"
        ), unittest.mock.patch(f"{__name__}.findings", return_value=[]):
            notices = stale_inventory()
        self.assertTrue(any("ACCEPTED_SITES" in notice for notice in notices), notices)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("enforce", "report"), default="enforce")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(GuardSelfTest)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        return 0 if result.wasSuccessful() else 1
    found = violations()
    for item in found:
        print(f"NSH-008 [{args.mode}]: {item}")
    for notice in stale_inventory():
        print(f"NSH-008 [notice]: {notice}")
    print(
        f"nsh numeric role guard: findings={len(found)} "
        f"accepted={len(ACCEPTED_SITES)}"
    )
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
