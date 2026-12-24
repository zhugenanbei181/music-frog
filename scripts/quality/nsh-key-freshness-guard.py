#!/usr/bin/env python3
"""NSH-022: a keyed row delivers a changing fact, it does not freeze it.

`nsh_core::element::each(items, key, row)` keeps a row while its key stays:
"one that stays keeps its nodes and bindings, and gets its item and index as
signals that follow it". So a row closure that reads its item once
(`row.get_untracked()`, or `row.get()` outside a reactive context) renders a
snapshot - and every fact the owner later changes under the same key stays on
screen as it first looked. The measured defect was the Runtime page: its rows
were keyed by identity but their content was built from one `get_untracked()`,
so a channel version or a core resource count could change and the row kept
the old text. The fix was to build the content inside `dynamic(...)`; the key
kept naming the row.

The rule this guard holds, exactly:

* for every `each(...)` row in the shipped NSH source, a one-shot read of the
  row signal at the top level of the row closure (not inside `dynamic(...)`
  and not inside a closure) may only expose fields that are
  - **identity** (`id`, `name`, `key`, `path`, `route`, `fence`, `scope`,
    `code`, `kind`, `index`, `target`, `page`, `ticket`, `sid` - a field that
    names the row rather than a fact it shows), or
  - **carried by the key**: the key closure reads the same field, so a change
    to it changes the key and `each` makes a new row (`doctor.rs` and
    `connections.rs` key on their facts and rebuild inside `dynamic`; both are
    accepted, by either clause).

  `profiles.rs` is the deliberate identity-only case: its key is the profile
  id so a keyed list keeps the element that owns an open disclosure and the
  keyboard focus, and `profile_row` reads every rendered fact through
  `row.with(...)`.

The three reactive shapes are all accepted: a read through a closure
(`proxies_row_actions.rs` hands `expanded: impl Fn() -> bool`), content built
inside `dynamic(...)` (`runtime.rs`, `doctor.rs`, `proxies_list.rs`,
`connections.rs`), and an identity field in the key (`profiles.rs`).

The guard reads the key method (`fn key(&self)`) in the same file when the key
is `row.key()`; a key it cannot read is not guessed at. It analyses the row
closure the source shows, not the helpers the closure calls - a fact frozen
inside a helper is a blind spot, stated here rather than papered over.

`ACCEPTED_FROZEN_ROWS` records the rows that still freeze a field. It is a
ratchet, not an exemption list: an entry may only shrink, a stale entry is
reported for deletion, and a new frozen row is a finding at once.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import unittest
import unittest.mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from rust_syntax import mask_comments, mask_test_items  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
NSH = ROOT / "crates/infiltrator-nsh/src"
PAGES = NSH / "pages"

EACH = re.compile(r"\beach\s*\(")
FUNCTION = re.compile(r"(?<![\w])(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z_][\w]*)\s*\(")
READ = re.compile(r"\b(\w+)\s*\.\s*(get_untracked|get)\s*\(\s*\)")
DYNAMIC = re.compile(r"\bdynamic\s*\(")
CLOSURE_START = re.compile(r"(?:move\s+)?\|[^|\n]*\||\|\|")
MATCH = re.compile(r"\bmatch\s*$")
LET = re.compile(r"\b(?:if\s+)?let\b")

# A field that names the row, not a fact it shows: freezing it is harmless
# because a different value is a different row.
IDENTITY = re.compile(
    r"^(?:[a-z0-9]+_)*(?:id|key|name|path|route|fence|scope|code|kind|index|target|page|ticket|sid)$"
)

# Accessors that return a view of a value rather than a rendered fact.
IGNORED_ACCESSORS = frozenset(
    {
        "clone",
        "as_str",
        "as_deref",
        "to_string",
        "to_owned",
        "len",
        "is_empty",
        "iter",
        "into_iter",
        "get",
        "unwrap_or",
        "unwrap_or_default",
        "map",
        "collect",
        "join",
        "contains",
        "replace",
        "trim",
    }
)

Finding = tuple[str, str, str]

# The rows that still freeze a field, keyed by (file, field), with one line on
# why. A ratchet: it may only shrink, and a stale entry is reported.
ACCEPTED_FROZEN_ROWS: dict[tuple[str, str], tuple[int, str]] = {}


def match_paren(text: str, opening: int) -> int:
    """Index of the `)` that closes the `(` at `opening`."""
    depth = 0
    index = opening
    while index < len(text):
        char = text[index]
        if char == '"':
            index += 1
            while index < len(text) and text[index] != '"':
                if text[index] == "\\":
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


def match_brace(text: str, opening: int) -> int:
    """Index of the `}` that closes the `{` at `opening`."""
    depth = 0
    index = opening
    while index < len(text):
        char = text[index]
        if char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return index
        index += 1
    return -1


def split_args(text: str) -> list[str]:
    """Split the inside of one call into its top-level arguments.

    A closure's parameter list is not a separator: `each(items, key,
    move |row, _| row.draw())` has three arguments, not four. Pipes are read
    as a parameter list only where a closure can start, so a bitwise-or in an
    expression stays ordinary code.
    """
    args: list[str] = []
    depth = 0
    current: list[str] = []
    index = 0
    in_params = False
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
        if char == "|" and depth == 0:
            if in_params:
                in_params = False
            else:
                before = "".join(current).rstrip()
                if not before or before[-1] in "(,=;{[>" or before.endswith("move"):
                    if text[index : index + 2] == "||":
                        current.append("||")
                        index += 2
                        continue
                    in_params = True
        elif not in_params:
            if char in "([{":
                depth += 1
            elif char in ")]}":
                depth -= 1
        if char == "," and depth == 0 and not in_params:
            args.append("".join(current).strip())
            current = []
            index += 1
            continue
        current.append(char)
        index += 1
    if current:
        args.append("".join(current).strip())
    return args


def relative(path: pathlib.Path) -> str:
    """The path as the tree names it, whether it lives under the repo or not."""
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def line_of(source: str, position: int) -> int:
    """The one-based line of a source position."""
    return source.count("\n", 0, position) + 1


def function_bodies(source: str) -> dict[str, str]:
    """The body of every `fn` a file declares, by name (the first one wins)."""
    bodies: dict[str, str] = {}
    for match in FUNCTION.finditer(source):
        opening = source.index("(", match.end() - 1)
        closing = match_paren(source, opening)
        if closing < 0:
            continue
        brace = source.find("{", closing)
        if brace < 0:
            continue
        end = match_brace(source, brace)
        if end > 0:
            bodies.setdefault(match.group(1), source[brace : end + 1])
    return bodies


def pattern_fields(pattern: str) -> set[str]:
    """The fields one Rust pattern binds (`Row::Member { a, b, .. }` -> a, b)."""
    fields: set[str] = set()
    for block in re.finditer(r"[A-Za-z_]\w*(?:::[A-Za-z_]\w*)*\s*\{([^{}]*)\}", pattern):
        for item in split_args(block.group(1)):
            item = item.strip()
            if item == "..":
                continue
            name = item.split(":", 1)[0].strip()
            if re.fullmatch(r"[a-z_]\w*", name):
                fields.add(name)
    return fields


def key_method_fields(source: str, method: str) -> set[str] | None:
    """The row fields one `fn <method>(&self)` reads, or None when unreadable."""
    bodies = function_bodies(source)
    body = bodies.get(method)
    if body is None:
        return None
    fields = {
        match.group(1)
        for match in re.finditer(r"\bself\s*\.\s*([a-z_]\w*)", body)
        if not re.match(r"\s*\(", body[match.end() :])
    }
    fields |= pattern_fields(body)
    return fields


def closure_param_names(closure: str) -> list[str]:
    """The names the first parameter of a closure binds."""
    match = CLOSURE_START.search(closure)
    if match is None:
        return []
    inside = match.group(0)
    inside = inside[len("move") :].strip() if inside.startswith("move") else inside
    inside = inside.strip("|")
    first = split_args(inside)[0] if split_args(inside) else ""
    pattern = first.split(":", 1)[0]
    return re.findall(r"[a-z_]\w*", pattern)


def closure_body(closure: str) -> str:
    """The text after a closure's parameter list."""
    match = CLOSURE_START.search(closure)
    return closure[match.end() :] if match else closure


def expression_end(text: str, start: int) -> int:
    """Where the expression at `start` ends: its statement, argument or block."""
    depth = 0
    index = start
    while index < len(text):
        char = text[index]
        if char in "([{":
            depth += 1
        elif char in ")]}":
            if depth == 0:
                return index
            depth -= 1
        elif char in ";," and depth == 0:
            return index
        index += 1
    return len(text)


def closure_spans(text: str) -> list[tuple[int, int]]:
    """Every closure literal's span, its body included."""
    spans: list[tuple[int, int]] = []
    for match in CLOSURE_START.finditer(text):
        before = text[: match.start()].rstrip()
        if before and before[-1] not in "(,=;{[]>:":
            continue
        start = match.end()
        if start < len(text) and text[start] == "{":
            end = match_brace(text, start)
        else:
            end = expression_end(text, start)
        if end > start:
            spans.append((match.start(), end))
    return spans


def dynamic_spans(text: str) -> list[tuple[int, int]]:
    """Every `dynamic(...)` call's span."""
    spans: list[tuple[int, int]] = []
    for match in DYNAMIC.finditer(text):
        closing = match_paren(text, match.end() - 1)
        if closing > 0:
            spans.append((match.start(), closing))
    return spans


def inside(spans: list[tuple[int, int]], position: int) -> bool:
    """Whether a position sits inside one of the spans."""
    return any(start <= position <= end for start, end in spans)


def later_field_accesses(text: str, binding: str) -> set[str]:
    """The fields read off one local binding, methods excluded."""
    fields: set[str] = set()
    for match in re.finditer(rf"\b{binding}\s*\.\s*([a-z_]\w*)", text):
        if text[match.end() : match.end() + 1] == "(":
            continue
        fields.add(match.group(1))
    return fields


def frozen_fields(text: str, read: re.Match[str]) -> set[str]:
    """The row fields one one-shot read exposes to the element it builds."""
    fields: set[str] = set()
    after = text[read.end() :]
    direct = re.match(r"\s*\.\s*([a-z_]\w*)", after)
    if direct and after[direct.end() : direct.end() + 1] != "(":
        fields.add(direct.group(1))
    before = text[: read.start()]
    if MATCH.search(before):
        opening = text.find("{", read.end())
        if opening >= 0:
            closing = match_brace(text, opening)
            block = text[opening : closing + 1] if closing > 0 else ""
            fields |= pattern_fields(block)
    assignment = before.rstrip()
    if assignment.endswith("="):
        keyword = None
        for match in LET.finditer(before):
            keyword = match
        if keyword is not None:
            pattern = before[keyword.end() :].rstrip().rstrip("=")
            if "{" in pattern:
                fields |= pattern_fields(pattern)
            elif re.fullmatch(r"\s*[a-z_]\w*\s*", pattern):
                fields |= later_field_accesses(text[read.end() :], pattern.strip())
    return fields


def key_fields(source: str, key_argument: str) -> set[str] | None:
    """The row fields a key closure reads, or None when the key is opaque."""
    param = closure_param_names(key_argument)
    body = closure_body(key_argument)
    if not param:
        return None
    receiver = param[0]
    if re.search(rf"\b{re.escape(receiver)}\b(?!\s*\.)", body):
        # The key hands the whole row to something else (a helper, a hash):
        # what it reads is not visible here, so it is not guessed at.
        return None
    fields: set[str] = set()
    for match in re.finditer(rf"\b{re.escape(receiver)}\s*\.\s*([a-z_]\w*)", body):
        name = match.group(1)
        if body[match.end() : match.end() + 1] == "(":
            if name in IGNORED_ACCESSORS:
                continue
            resolved = key_method_fields(source, name)
            if resolved is None:
                return None
            fields |= resolved
        else:
            fields.add(name)
    return fields


def each_rows(source: str) -> list[tuple[re.Match[str], list[str]]]:
    """Every `each(...)` call with its top-level arguments."""
    rows: list[tuple[re.Match[str], list[str]]] = []
    for match in EACH.finditer(source):
        opening = match.end() - 1
        closing = match_paren(source, opening)
        if closing < 0:
            continue
        rows.append((match, split_args(source[opening + 1 : closing])))
    return rows


def row_findings(name: str, source: str) -> list[Finding]:
    """Every frozen field of one module's keyed rows."""
    found: list[Finding] = []
    for match, arguments in each_rows(source):
        if len(arguments) < 3:
            continue
        key, row = arguments[1], arguments[2]
        fields = key_fields(source, key)
        if fields is None:
            # A key the guard cannot read is not guessed at.
            continue
        params = closure_param_names(row)
        if not params:
            continue
        body = closure_body(row)
        reactive = closure_spans(body) + dynamic_spans(body)
        for read in READ.finditer(body):
            if read.group(1) not in params:
                continue
            if inside(reactive, read.start()):
                continue
            for field in sorted(frozen_fields(body, read)):
                if IDENTITY.match(field) or field in fields:
                    continue
                found.append(
                    (
                        relative(PAGES / f"{name}.rs"),
                        field,
                        f"{relative(PAGES / f'{name}.rs')}:{line_of(source, match.start())}: "
                        f"the row keyed at `{key}` reads `{field}` once from the row "
                        "snapshot and never again; the fact is neither identity nor "
                        "carried by the key, so a change under the same key keeps "
                        "the old render. Build the content inside `dynamic(...)` or "
                        "read it through a closure",
                    )
                )
    return found


def modules(nsh: pathlib.Path = NSH) -> list[pathlib.Path]:
    """Every shipped NSH module, tests excluded."""
    return [
        path
        for path in sorted(nsh.rglob("*.rs"))
        if not path.stem.endswith(("_tests", "_test")) and path.stem != "tests"
    ]


def all_findings(nsh: pathlib.Path = NSH) -> list[Finding]:
    """Every frozen row before the ratchet."""
    found: list[Finding] = []
    for path in modules(nsh):
        source = mask_test_items(mask_comments(path.read_text(encoding="utf-8")))
        found.extend(row_findings(path.stem, source))
    return found


def accepted_count(
    accepted: dict[tuple[str, str], tuple[int, str]], file: str, field: str
) -> int:
    """How many findings of one (file, field) the ratchet records.

    The entries are tree-relative, so the same layout matches whether the
    guard runs on the repo or on a copy of it.
    """
    if (file, field) in accepted:
        return accepted[(file, field)][0]
    return sum(
        count
        for (accepted_file, accepted_field), (count, _reason) in accepted.items()
        if accepted_field == field and file.endswith("/" + accepted_file)
    )


def covered(
    findings: list[Finding],
    accepted: dict[tuple[str, str], tuple[int, str]],
) -> list[Finding]:
    """The findings no accepted entry covers, in order."""
    seen: dict[tuple[str, str], int] = {}
    fresh: list[Finding] = []
    for finding in findings:
        key = (finding[0], finding[1])
        if seen.get(key, 0) < accepted_count(accepted, *key):
            seen[key] = seen.get(key, 0) + 1
        else:
            fresh.append(finding)
    return fresh


def violations(
    nsh: pathlib.Path = NSH,
    accepted: dict[tuple[str, str], tuple[int, str]] | None = None,
) -> list[str]:
    """Every uncovered frozen row of one NSH tree, as the gate prints it."""
    accepter = ACCEPTED_FROZEN_ROWS if accepted is None else accepted
    return [message for _file, _field, message in covered(all_findings(nsh), accepter)]


def stale_inventory(
    nsh: pathlib.Path = NSH,
    accepted: dict[tuple[str, str], tuple[int, str]] | None = None,
) -> list[str]:
    """Accepted entries that no longer occur: the list may only shrink."""
    accepter = ACCEPTED_FROZEN_ROWS if accepted is None else accepted
    live: dict[tuple[str, str], int] = {}
    for file, field, _message in all_findings(nsh):
        live[(file, field)] = live.get((file, field), 0) + 1
    notices: list[str] = []
    for key, (count, reason) in sorted(accepter.items()):
        now = sum(
            occurrence
            for (file, field), occurrence in live.items()
            if field == key[1] and (file == key[0] or file.endswith("/" + key[0]))
        )
        if now < count:
            notices.append(
                f"ACCEPTED_FROZEN_ROWS entry {key[0]}:{key[1]} occurs "
                f"{now} time(s) now, {count} recorded: {reason}; "
                "delete or tighten it so the list keeps shrinking"
            )
    return notices


def violations_with(planted: str, target: pathlib.Path) -> list[str]:
    """Run the guard over one planted file, as the live tree's rules see it."""
    real = pathlib.Path.read_text

    def fake(self, *args, **kwargs):
        if self == target:
            return planted
        return real(self, *args, **kwargs)

    with unittest.mock.patch.object(pathlib.Path, "read_text", autospec=True) as read_text:
        read_text.side_effect = fake
        return violations()


LOGS = PAGES / "logs.rs"


class GuardSelfTest(unittest.TestCase):
    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(violations(), [])

    def test_a_frozen_fact_in_an_identity_keyed_row_is_caught(self) -> None:
        """The Runtime defect: identity key, snapshot content, no dynamic."""
        page = LOGS.read_text(encoding="utf-8")
        planted = page.replace(
            'format!("log:{:?}:{}:{}", self.id, self.label, self.detail)',
            'format!("log:{:?}", self.id)',
            1,
        )
        self.assertNotEqual(planted, page)
        found = violations_with(planted, LOGS)
        self.assertTrue(
            any(f"reads `{field}`" in item for field in ("label", "detail") for item in found),
            found,
        )

    def test_a_fact_in_the_key_is_not_a_freeze(self) -> None:
        """A key that carries the fact remakes the row when it changes."""
        self.assertEqual([item for item in all_findings() if "logs" in item[0]], [])

    def test_a_dynamic_row_is_not_a_freeze(self) -> None:
        """doctor keys on its facts, but its content is built inside dynamic."""
        self.assertEqual([item for item in all_findings() if "doctor" in item[0]], [])

    def test_an_identity_key_with_reactive_content_is_not_a_freeze(self) -> None:
        """profiles keys on the profile id so the open disclosure and focus stay."""
        self.assertEqual([item for item in all_findings() if "profiles" in item[0]], [])

    def test_the_runtime_row_stays_reactive(self) -> None:
        self.assertEqual([item for item in all_findings() if "runtime" in item[0]], [])

    def test_a_fact_read_through_a_closure_is_not_a_freeze(self) -> None:
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    view().child(each(\n"
            "        move || rows.get(),\n"
            "        |row: &Row| row.id.clone(),\n"
            "        move |row, _| button().selected(move || row.with(|r| r.selected)),\n"
            "    ))\n"
            "}\n"
        )
        self.assertEqual(row_findings("planted", source), [])

    def test_a_field_the_key_carries_is_not_a_freeze(self) -> None:
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    view().child(each(\n"
            "        move || rows.get(),\n"
            "        |row: &Row| row.label.clone(),\n"
            "        move |row, _| {\n"
            "            let Row { label, .. } = row.get_untracked();\n"
            "            text(label)\n"
            "        },\n"
            "    ))\n"
            "}\n"
        )
        self.assertEqual(row_findings("planted", source), [])

    def test_a_field_the_key_does_not_carry_is_caught(self) -> None:
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    view().child(each(\n"
            "        move || rows.get(),\n"
            "        |row: &Row| row.label.clone(),\n"
            "        move |row, _| {\n"
            "            let Row { detail, .. } = row.get_untracked();\n"
            "            text(detail)\n"
            "        },\n"
            "    ))\n"
            "}\n"
        )
        found = row_findings("planted", source)
        self.assertEqual([field for _f, field, _m in found], ["detail"])
        self.assertTrue(any("reads `detail`" in message for _f, _field, message in found))

    def test_an_identity_field_is_not_a_freeze(self) -> None:
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    view().child(each(\n"
            "        move || rows.get(),\n"
            "        |row: &Row| row.id.clone(),\n"
            "        move |row, _| {\n"
            "            let id = row.get_untracked().id;\n"
            "            button().test_id(&id)\n"
            "        },\n"
            "    ))\n"
            "}\n"
        )
        self.assertEqual(row_findings("planted", source), [])

    def test_an_opaque_key_is_not_guessed_at(self) -> None:
        """A key the guard cannot read is skipped, not assumed identity."""
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    view().child(each(\n"
            "        move || rows.get(),\n"
            "        |row: &Row| opaque(row),\n"
            "        move |row, _| {\n"
            "            let Row { label, .. } = row.get_untracked();\n"
            "            text(label)\n"
            "        },\n"
            "    ))\n"
            "}\n"
        )
        self.assertEqual(row_findings("planted", source), [])

    def test_a_comment_is_not_a_frozen_row(self) -> None:
        source = (
            "fn planted() -> impl IntoElement {\n"
            "    // each(rows, |row| row.key(), |row, _| row.get_untracked())\n"
            "    view()\n"
            "}\n"
        )
        self.assertEqual(row_findings("planted", source), [])

    def test_a_stale_inventory_entry_is_reported(self) -> None:
        notices = stale_inventory(accepted={("planted.rs", "gone"): (1, "no longer frozen")})
        self.assertTrue(any("ACCEPTED_FROZEN_ROWS" in notice for notice in notices), notices)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=["report", "enforce"], default="report")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--nsh-root", type=pathlib.Path, default=NSH)
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(GuardSelfTest)
        return 0 if unittest.TextTestRunner(verbosity=0).run(suite).wasSuccessful() else 1
    found = violations(args.nsh_root)
    for item in found:
        print(f"NSH-022 [{args.mode}]: {item}")
    for notice in stale_inventory(args.nsh_root):
        print(f"NSH-022 [notice]: {notice}")
    print(
        f"nsh key freshness guard: findings={len(found)} "
        f"accepted={sum(count for count, _ in ACCEPTED_FROZEN_ROWS.values())}"
    )
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
