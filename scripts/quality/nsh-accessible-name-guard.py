#!/usr/bin/env python3
"""NSH-007: one word may not name two actions on one frame.

The GTK shell publishes an accessible name per view: its own
`accessibility_label` if it has one, else the texts inside it. A screen reader
and a headless selector both read that one string, so one word that names two
different actions is one target twice over. The measured defect was exactly
that: the sidebar's collapse affordance and a proxy group's disclosure toggle
both read "Collapse" - two different locale keys, `nav_sidebar_toggle_collapse`
and `rules_collapse`, one English word - so `text:Collapse` matched two
pressable views and the proxies keyboard readback drove the wrong one.

An action is identified by the locale key it resolves, because the key is the
only identity the source can prove: two controls that read the same key are
treated as one action rendered twice (every group row has its own "Expand"),
while two controls that read different keys are different actions even when
their copy happens to collide. A key reused by two different builders is the
one case that identity cannot decide - it may be one action on exclusive
branches or two actions that grabbed one word - so the guard reports it as a
notice for a reviewer instead of guessing. The rules are:

* **one copy, one key, per frame** - in a frame, no two locale keys may
  resolve to the same string in either locale;
* **a glyph-only control still has a name** - an icon button with no text and
  no `accessibility_label` is nameless, and a nameless button is unreachable
  for a screen reader;
* **the shell's chrome keeps its own dialect** - the navigation column's own
  toggle names the column it moves ("Hide navigation" / "Show navigation"),
  so it can never collide with a content-area disclosure word.

A frame is what is mounted at once: the shell chrome (sidebar and title bar)
plus one page of the stack. That union is why the guard compares a page
against the chrome and not only against itself.

The words' single owner is the shared locale catalog
(`crates/infiltrator-shared/src/locales_table*.rs`); this guard reads it and
never keeps a second copy of any label. Sites already colliding in the tree are
listed with their reason in `ACCEPTED_SHARED_NAMES` / `ACCEPTED_NAMELESS_GLYPHS`:
a new collision fails, and an entry that no longer matches is reported so the
list can only shrink.

Usage:
    python3 scripts/quality/nsh-accessible-name-guard.py [--mode report|enforce]
    python3 scripts/quality/nsh-accessible-name-guard.py --self-test
"""

from __future__ import annotations

import argparse
import collections
import pathlib
import re
import sys
import unittest
import unittest.mock
from functools import lru_cache

ROOT = pathlib.Path(__file__).resolve().parents[2]
NSH = ROOT / "crates/infiltrator-nsh/src"
LOCALE_DIR = ROOT / "crates/infiltrator-shared/src"

# Existing collisions, anchored by (frame, the sorted keys that share a copy).
# Each one is real debt: a selector by that word matches two pressable views.
# An entry is not a licence - it must be deleted when its collision is fixed,
# and the guard says so when it no longer matches.
ACCEPTED_SHARED_NAMES: dict[tuple[str, tuple[str, ...]], str] = {
    ("proxies", ("common_retry", "proxies_search_retry")): (
        "the order review's Retry and the search failure's Retry both read 'Retry'; "
        "each needs its own word (the order apply is a reorder, not a retry)"
    ),
    ("profiles", ("aggregator_template_delete", "delete")): (
        "the aggregation template's Delete and a named override's Delete both read "
        "'Delete'; the template one should say what it deletes"
    ),
    ("profiles", ("edit", "profiles_named_override_edit")): (
        "a catalog row's Edit and a named override's Edit both read 'Edit'; the "
        "override one should say what it edits"
    ),
    ("rules", ("btn_cancel", "modal_cancel")): (
        "the cleanup confirmation's Cancel and the trace override's Cancel both "
        "read 'Cancel'; one of them should name its own review"
    ),
}

# Existing glyph-only controls with no accessible name, anchored by
# (file, the control's identity: its test id template, else its function).
ACCEPTED_NAMELESS_GLYPHS: dict[tuple[str, str], str] = {
    ("crates/infiltrator-nsh/src/pages/overview_cards.rs", "overview-card-{direction}-{}"): (
        "a card move control drawn as a bare arrow; it needs an accessibility_label"
    ),
    ("crates/infiltrator-nsh/src/pages/profile_row.rs", "move_button"): (
        "a catalog row move control drawn as a bare arrow; it needs an accessibility_label"
    ),
    ("crates/infiltrator-nsh/src/pages/proxies_row_actions.rs", "proxies-group-{direction}-{}"): (
        "a group order move control drawn as a bare arrow; it needs an accessibility_label"
    ),
    ("crates/infiltrator-nsh/src/pages/rules.rs", "move_button"): (
        "a rule move control drawn as a bare arrow; it needs an accessibility_label"
    ),
}

# The shell chrome that is mounted beside every page.
CHROME_FILES = (
    "components/sidebar.rs",
    "shell.rs",
    "shell_navigation_bar.rs",
    "shell_navigation_preview.rs",
)

# The locale tables are the single owner of every user-visible word.
LOCALE_ENTRY = re.compile(r'"([a-z0-9_]+)"\s*=>\s*"((?:[^"\\]|\\.)*)"')
# `#[path = "..."] mod name;` - a page's own file plus its siblings.
PATH_MODULE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]\s*\n?\s*mod\s+(\w+)\s*;')
# `pub(crate) mod name;` - the page list of `pages.rs`.
MODULE_DECL = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;", re.MULTILINE)
# The pressable primitive of this surface.
BUTTON_CALL = re.compile(r"(?<![\w:.])button\s*\(\s*\)")
# Any call, so the guard can resolve a helper's own label parameter.
CALL = re.compile(r"(?<![\w:.])((?:[A-Za-z_][\w]*::)*)([a-z_][\w]*)\s*\(")
# The one shared translation entry point of this surface.
TR_CALL = re.compile(r'store::tr\(\s*"([a-z0-9_]+)"')
# A translation of a value the guard cannot see as a literal.
TR_VALUE = re.compile(r"store::tr\(\s*([a-z_][\w]*)")
# A local binding that carries a key.
LET_BINDING = re.compile(r"let\s+([a-z_][\w]*)\s*(?::[^=;]+)?=\s*")
# A text node, whose content is part of the name when nothing labels it.
TEXT_CALL = re.compile(r"(?<![\w:.])text\s*\(")
# A glyph, which paints no name.
GLYPH_CALL = re.compile(r"\b(icon_svg|icon_tile|svg|image)\s*\(")
# The explicit accessible name of a view.
ACCESSIBILITY_LABEL = re.compile(r"\.accessibility_label\s*\(")
# The test id of a view, used to name the offending site.
TEST_ID = re.compile(r'\.test_id\s*\(\s*(?:&?format!\(\s*)?"([^"]*)"')
# A function definition, to name a site that has no test id.
FUNCTION = re.compile(r"(?<![\w])(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z_][\w]*)\s*\(")
# The shared helpers whose label argument is the copy the control shows.
LABEL_HELPERS = frozenset(
    {
        "action_label",
        "numeric_action_label",
        "action_button",
        "header_button",
        "header_button_when",
        "conflict_action",
        "conflict_local_button",
        "segmented_item",
        "disclosure_header",
        "nav_row",
        "action_row_button",
    }
)


def read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8")


@lru_cache(maxsize=None)
def source_of(path: pathlib.Path) -> str:
    """One file's source, read once: the guard scans the tree repeatedly."""
    return path.read_text(encoding="utf-8")


@lru_cache(maxsize=None)
def locale_tables() -> dict[str, dict[str, str]]:
    """Every locale table of the shared catalog, one map per language."""
    tables: dict[str, dict[str, str]] = {"zh-CN": {}, "en-US": {}}
    for path in sorted(LOCALE_DIR.glob("locales_table*.rs")):
        language = "en-US" if re.search(r"_en(?:_|$)", path.stem) else "zh-CN"
        for key, copy in LOCALE_ENTRY.findall(source_of(path)):
            tables[language].setdefault(key, copy)
    return tables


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


def split_args(text: str) -> list[str]:
    """Split the inside of one call into its top-level arguments."""
    args: list[str] = []
    depth = 0
    current: list[str] = []
    index = 0
    while index < len(text):
        char = text[index]
        if char == '"':
            end = index + 1
            while end < len(text) and text[end] != '"':
                if text[end] == "\\":
                    end += 1
                end += 1
            current.append(text[index : end + 1])
            index = end + 1
            continue
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        if char == "," and depth == 0:
            args.append("".join(current).strip())
            current = []
            index += 1
            continue
        current.append(char)
        index += 1
    if current:
        args.append("".join(current).strip())
    return args


def call_arguments(source: str, opening: int) -> list[str]:
    closing = match_paren(source, opening)
    return [] if closing < 0 else split_args(source[opening + 1 : closing])


def literal_key(argument: str) -> str | None:
    """The locale key of a string-literal argument, if it is one."""
    match = re.fullmatch(r'"([a-z0-9_]+)"', argument.strip())
    return match.group(1) if match else None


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
    """The name of the function a source position sits in."""
    name = "<file scope>"
    for match in FUNCTION.finditer(source, 0, position):
        name = match.group(1)
    return name


def function_bodies(source: str) -> list[tuple[str, list[str], str]]:
    """(name, parameters, body) of every function of one source file."""
    found: list[tuple[str, list[str], str]] = []
    for match in FUNCTION.finditer(source):
        opening = source.index("(", match.end() - 1)
        closing = match_paren(source, opening)
        if closing < 0:
            continue
        body_start = source.find("{", closing)
        if body_start < 0:
            continue
        depth = 0
        index = body_start
        while index < len(source):
            if source[index] == "{":
                depth += 1
            elif source[index] == "}":
                depth -= 1
                if depth == 0:
                    break
            index += 1
        found.append(
            (
                match.group(1),
                split_args(source[opening + 1 : closing]),
                source[body_start : index + 1],
            )
        )
    return found


@lru_cache(maxsize=None)
def helper_label_parameters() -> dict[str, int]:
    """The parameter index of a shared helper that carries its label."""
    resolved: dict[str, int] = {}
    for path in sorted(NSH.rglob("*.rs")):
        source = source_of(path)
        for name, params, body in function_bodies(source):
            if name not in LABEL_HELPERS:
                continue
            for match in TR_VALUE.finditer(body):
                variable = match.group(1)
                for index, parameter in enumerate(params):
                    if parameter.split(":")[0].strip() == variable:
                        resolved.setdefault(name, index)
    return resolved


def local_binding_keys(source: str, position: int, variable: str) -> set[str]:
    """Every literal key a local `let variable = ...` may carry."""
    prefix = source[:position]
    bindings = list(LET_BINDING.finditer(prefix))
    matching = [binding for binding in bindings if binding.group(1) == variable]
    if not matching:
        return set()
    start = matching[-1].end()
    end = start
    depth = 0
    while end < len(source):
        char = source[end]
        if char in "({[":
            depth += 1
        elif char in ")}]":
            if depth == 0:
                break
            depth -= 1
        elif char == ";" and depth == 0:
            break
        end += 1
    return set(TR_CALL.findall(source[start:end]))


def module_children(path: pathlib.Path) -> list[pathlib.Path]:
    """The sibling files one file pulls in with `#[path] mod`."""
    children = []
    for match in PATH_MODULE.finditer(source_of(path)):
        child = path.parent / match.group(1)
        if child.exists():
            children.append(child)
    return children


@lru_cache(maxsize=None)
def page_frames() -> list[tuple[str, list[pathlib.Path]]]:
    """(page, files) for every page of the stack, chrome included.

    A page is judged while the chrome is mounted beside it: that union is
    the frame a selector actually runs against.
    """
    chrome = [NSH / name for name in CHROME_FILES if (NSH / name).is_file()]
    frames: list[tuple[str, list[pathlib.Path]]] = []
    pages = NSH / "pages.rs"
    if pages.is_file():
        for match in MODULE_DECL.finditer(read(pages)):
            name = match.group(1)
            page = NSH / "pages" / f"{name}.rs"
            if not page.exists():
                continue
            files: list[pathlib.Path] = []

            def collect(current: pathlib.Path) -> None:
                files.append(current)
                for child in module_children(current):
                    collect(child)

            collect(page)
            frames.append((name, files + chrome))
    if chrome:
        frames.append(("shell-chrome", chrome))
    return frames


def translation_keys(text: str) -> set[str]:
    """Every locale key a `store::tr(...)` call in one span may resolve to.

    The call has three shapes in this surface: a literal key, a key behind an
    `if` (the chrome toggle names one thing or the other), and a key behind a
    local binding. Reading every literal inside the call's parentheses covers
    the first two without a second pattern.
    """
    keys: set[str] = set()
    for match in re.finditer(r"store::tr\s*\(", text):
        opening = text.index("(", match.end() - 1)
        closing = match_paren(text, opening)
        if closing < 0:
            continue
        body = text[opening + 1 : closing]
        keys |= set(re.findall(r'"([a-z0-9_]+)"', body))
    return keys


def site_name_keys(source: str, block: str, position: int, helpers: dict[str, int]) -> set[str]:
    """Every locale key whose copy this control shows."""
    keys = translation_keys(block)
    for match in TR_VALUE.finditer(block):
        keys |= local_binding_keys(source, position, match.group(1))
    for match in CALL.finditer(block):
        index = helpers.get(match.group(2))
        if index is None:
            continue
        arguments = call_arguments(block, block.index("(", match.end() - 1))
        if index < len(arguments):
            key = literal_key(arguments[index])
            if key:
                keys.add(key)
    return keys


def explicit_name(block: str) -> bool:
    """Whether the control names itself through `accessibility_label`.

    A control with an explicit name is named even when the name is not a
    locale key the guard can read (a composed label, a formatted one); it is
    never the glyph-only case.
    """
    return bool(ACCESSIBILITY_LABEL.search(block))


def text_keys(source: str, block: str, position: int) -> set[str]:
    """The locale keys of the text nodes inside one control."""
    keys: set[str] = set()
    for match in TEXT_CALL.finditer(block):
        opening = block.index("(", match.end() - 1)
        closing = match_paren(block, opening)
        body = block[opening : closing + 1] if closing > 0 else ""
        keys |= translation_keys(body)
        for inner in TR_VALUE.finditer(body):
            keys |= local_binding_keys(source, position, inner.group(1))
    return keys


def control_sites(
    files: list[pathlib.Path], helpers: dict[str, int]
) -> list[dict[str, object]]:
    """Every pressable control of one frame and the facts the rules need."""
    sites: list[dict[str, object]] = []
    for path in files:
        source = source_of(path)
        relative = path.relative_to(ROOT).as_posix()
        for match in BUTTON_CALL.finditer(source):
            block = chained_block(source, match.start(), "button")
            test_id = TEST_ID.search(block)
            sites.append(
                {
                    "file": relative,
                    "line": source.count("\n", 0, match.start()) + 1,
                    "function": enclosing_function(source, match.start()),
                    "test_id": test_id.group(1) if test_id else None,
                    "keys": site_name_keys(source, block, match.start(), helpers)
                    | text_keys(source, block, match.start()),
                    "glyph": bool(GLYPH_CALL.search(block)),
                    "text": bool(TEXT_CALL.search(block)),
                    "named": explicit_name(block),
                }
            )
    return sites


def shared_name_findings(
    page: str,
    sites: list[dict[str, object]],
    tables: dict[str, dict[str, str]],
) -> list[str]:
    """One copy string that names two different keys in one frame."""
    by_copy: dict[str, dict[str, list[dict[str, object]]]] = collections.defaultdict(
        lambda: collections.defaultdict(list)
    )
    for site in sites:
        for key in site["keys"]:  # type: ignore[union-attr]
            for language, table in tables.items():
                copy = table.get(key)
                if copy is not None:
                    by_copy[copy][key].append(site)
    found: list[str] = []
    for copy, owners in sorted(by_copy.items()):
        if len(owners) < 2:
            continue
        keys = tuple(sorted(owners))
        if (page, keys) in ACCEPTED_SHARED_NAMES:
            continue
        detail = ", ".join(
            f"{key} at {site['file']}:{site['line']}"
            for key in keys
            for site in owners[key]
        )
        found.append(
            f"{page}: one accessible name '{copy}' names {len(keys)} different "
            f"actions: {detail}"
        )
    return found


def accepted_name_entries() -> set[tuple[str, tuple[str, ...]]]:
    """The accepted shared-name entries the live frames still contain."""
    helpers = helper_label_parameters()
    tables = locale_tables()
    present: set[tuple[str, tuple[str, ...]]] = set()
    for page, files in page_frames():
        sites = control_sites(files, helpers)
        by_copy: dict[str, dict[str, list[dict[str, object]]]] = collections.defaultdict(
            lambda: collections.defaultdict(list)
        )
        for site in sites:
            for key in site["keys"]:  # type: ignore[union-attr]
                for table in tables.values():
                    copy = table.get(key)
                    if copy is not None:
                        by_copy[copy][key].append(site)
        for owners in by_copy.values():
            if len(owners) >= 2:
                present.add((page, tuple(sorted(owners))))
    return present


def glyph_identity(site: dict[str, object]) -> tuple[str, str]:
    """The stable identity of one control: its test id template, else its function."""
    return (str(site["file"]), str(site["test_id"] or site["function"]))


def key_owner_notices(
    frames: list[tuple[str, list[pathlib.Path]]] | None = None,
    helpers: dict[str, int] | None = None,
) -> list[str]:
    """Keys one frame builds from several functions.

    The collision rule identifies an action by its key, which the source can
    prove. A key reused by two different builders is the one case that
    identity cannot decide: it may be one action rendered on exclusive
    branches, or two actions that grabbed the same word. The reader does not
    guess - it reports the pair so a reviewer can.
    """
    frames = page_frames() if frames is None else frames
    helpers = helper_label_parameters() if helpers is None else helpers
    notices: list[str] = []
    for page, files in frames:
        builders: dict[str, set[str]] = collections.defaultdict(set)
        for site in control_sites(files, helpers):
            for key in site["keys"]:  # type: ignore[union-attr]
                builders[key].add(str(site["function"]))
        for key, functions in sorted(builders.items()):
            if len(functions) > 1:
                notices.append(
                    f"{page}: key '{key}' is built by {len(functions)} functions "
                    f"({', '.join(sorted(functions))}); check they are one action "
                    "or give each its own word"
                )
    return notices


def violations(
    frames: list[tuple[str, list[pathlib.Path]]] | None = None,
    helpers: dict[str, int] | None = None,
    tables: dict[str, dict[str, str]] | None = None,
) -> list[str]:
    """Every shared accessible name of one frame, plus every nameless glyph."""
    frames = page_frames() if frames is None else frames
    helpers = helper_label_parameters() if helpers is None else helpers
    tables = locale_tables() if tables is None else tables
    found: list[str] = []
    for page, files in frames:
        sites = control_sites(files, helpers)
        found += shared_name_findings(page, sites, tables)
        for site in sites:
            if site["glyph"] and not site["text"] and not site["keys"] and not site["named"]:
                identity = glyph_identity(site)
                if identity in ACCEPTED_NAMELESS_GLYPHS:
                    continue
                found.append(
                    f"{page}: the glyph-only control {identity[0]}:{site['line']} "
                    f"({identity[1]}) publishes no accessible name"
                )
    return found


def stale_inventory() -> list[str]:
    """Accepted entries that no longer match: the list may only shrink."""
    notices: list[str] = []
    live_names = accepted_name_entries()
    for entry in sorted(ACCEPTED_SHARED_NAMES):
        if entry not in live_names:
            notices.append(
                f"ACCEPTED_SHARED_NAMES entry {entry[0]}: {list(entry[1])} no longer "
                "collides; delete it so the list keeps shrinking"
            )
    live_glyphs = {
        glyph_identity(site)
        for _page, files in page_frames()
        for site in control_sites(files, helper_label_parameters())
        if site["glyph"] and not site["text"] and not site["keys"] and not site["named"]
    }
    for entry in sorted(ACCEPTED_NAMELESS_GLYPHS):
        if entry not in live_glyphs:
            notices.append(
                f"ACCEPTED_NAMELESS_GLYPHS entry {entry[0]}:{entry[1]} no longer "
                "matches; delete it so the list keeps shrinking"
            )
    return notices


class GuardSelfTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tables = locale_tables()

    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(violations(), [])

    def test_the_sidebar_keeps_its_own_dialect(self) -> None:
        """The chrome toggle names the column it moves, not a content word."""
        self.assertEqual(self.tables["en-US"].get("nav_sidebar_hide"), "Hide navigation")
        self.assertEqual(self.tables["en-US"].get("nav_sidebar_show"), "Show navigation")
        self.assertEqual(self.tables["zh-CN"].get("nav_sidebar_hide"), "隐藏导航")
        self.assertEqual(self.tables["zh-CN"].get("nav_sidebar_show"), "显示导航")

    def test_the_retired_sidebar_words_are_gone(self) -> None:
        """The old pair is deleted from both tables: no second track remains."""
        for language, table in self.tables.items():
            with self.subTest(language=language):
                self.assertNotIn("nav_sidebar_toggle_collapse", table)
                self.assertNotIn("nav_sidebar_toggle_expand", table)

    def test_the_old_collapse_collision_is_caught(self) -> None:
        """The measured defect: chrome toggle and disclosure both 'Collapse'."""
        tables = {
            "zh-CN": {"rules_collapse": "折叠", "nav_sidebar_toggle_collapse": "收起"},
            "en-US": {"rules_collapse": "Collapse", "nav_sidebar_toggle_collapse": "Collapse"},
        }
        with unittest.mock.patch(
            f"{__name__}.control_sites",
            return_value=[
                {"file": "sidebar.rs", "line": 60, "function": "sidebar", "test_id": "shell-sidebar-toggle", "keys": {"nav_sidebar_toggle_collapse"}, "glyph": True, "text": True, "named": False},
                {"file": "proxies_row_actions.rs", "line": 60, "function": "group_toggle_button", "test_id": None, "keys": {"rules_collapse"}, "glyph": False, "text": True, "named": False},
            ],
        ):
            found = violations(frames=[("planted", [])], tables=tables)
        self.assertTrue(
            any("names 2 different actions" in item and "'Collapse'" in item for item in found),
            found,
        )

    def test_the_new_sidebar_words_do_not_collide(self) -> None:
        """The shipped fix: the chrome names the column, the disclosure its own."""
        tables = {
            "zh-CN": {"rules_collapse": "折叠", "nav_sidebar_hide": "隐藏导航"},
            "en-US": {"rules_collapse": "Collapse", "nav_sidebar_hide": "Hide navigation"},
        }
        with unittest.mock.patch(
            f"{__name__}.control_sites",
            return_value=[
                {"file": "sidebar.rs", "line": 60, "function": "sidebar", "test_id": "shell-sidebar-toggle", "keys": {"nav_sidebar_hide"}, "glyph": True, "text": True, "named": False},
                {"file": "proxies_row_actions.rs", "line": 60, "function": "group_toggle_button", "test_id": None, "keys": {"rules_collapse"}, "glyph": False, "text": True, "named": False},
            ],
        ):
            self.assertEqual(violations(frames=[("planted", [])], tables=tables), [])

    def test_one_action_rendered_twice_is_not_a_collision(self) -> None:
        """Per-row toggles read one key: one action, repeated on purpose."""
        with unittest.mock.patch(
            f"{__name__}.control_sites",
            return_value=[
                {"file": "proxies_row_actions.rs", "line": 60, "function": "group_toggle_button", "test_id": None, "keys": {"rules_expand"}, "glyph": False, "text": True, "named": False},
                {"file": "proxies_row_actions.rs", "line": 90, "function": "detail_toggle_button", "test_id": None, "keys": {"rules_expand"}, "glyph": False, "text": True, "named": False},
            ],
        ):
            self.assertEqual(violations(frames=[("planted", [])]), [])

    def test_a_glyph_only_control_without_a_name_is_caught(self) -> None:
        with unittest.mock.patch(
            f"{__name__}.control_sites",
            return_value=[
                {"file": "crates/infiltrator-nsh/src/pages/traffic.rs", "line": 399, "function": "clear", "test_id": "traffic-clear", "keys": set(), "glyph": True, "text": False, "named": False},
            ],
        ):
            found = violations(frames=[("planted", [])])
        self.assertTrue(any("publishes no accessible name" in item for item in found), found)

    def test_a_named_glyph_only_control_passes(self) -> None:
        with unittest.mock.patch(
            f"{__name__}.control_sites",
            return_value=[
                {"file": "crates/infiltrator-nsh/src/pages/traffic.rs", "line": 399, "function": "clear", "test_id": "traffic-clear", "keys": {"common_clear"}, "glyph": True, "text": False, "named": False},
            ],
        ):
            self.assertEqual(violations(frames=[("planted", [])]), [])

    def test_one_key_from_two_builders_is_reported_for_review(self) -> None:
        """The blind spot is reported, never silently accepted."""
        sites = [
            {"file": "proxies_row_actions.rs", "line": 60, "function": "group_toggle_button", "test_id": None, "keys": {"rules_collapse"}, "glyph": False, "text": True, "named": False},
            {"file": "proxies_row_actions.rs", "line": 272, "function": "focusable_details", "test_id": None, "keys": {"rules_collapse"}, "glyph": False, "text": True, "named": False},
        ]
        with unittest.mock.patch(f"{__name__}.control_sites", return_value=sites):
            notices = key_owner_notices(frames=[("proxies", [])])
        self.assertTrue(any("rules_collapse" in notice for notice in notices), notices)

    def test_a_stale_inventory_entry_is_reported(self) -> None:
        """An acceptance whose collision is gone must be deleted, not kept."""
        with unittest.mock.patch(
            f"{__name__}.accepted_name_entries", return_value=set()
        ), unittest.mock.patch(f"{__name__}.page_frames", return_value=[]), unittest.mock.patch(
            f"{__name__}.control_sites", return_value=[]
        ):
            notices = stale_inventory()
        self.assertTrue(any("ACCEPTED_SHARED_NAMES" in notice for notice in notices), notices)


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
        print(f"NSH-007 [{args.mode}]: {item}")
    for notice in stale_inventory() + key_owner_notices():
        print(f"NSH-007 [notice]: {notice}")
    print(
        f"nsh accessible name guard: findings={len(found)} "
        f"accepted={len(ACCEPTED_SHARED_NAMES) + len(ACCEPTED_NAMELESS_GLYPHS)}"
    )
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
