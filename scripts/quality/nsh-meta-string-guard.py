#!/usr/bin/env python3
"""NSH-006: a user-visible line states one fact, not a glued meta string.

Two reference UI-teaching catalogs (vercel-labs/web-interface-guidelines and
Moddingflow/better-design) name the same tell: a line that glues two or more
independent facts into one string with a middle dot, a pipe or a comma reads
as one run-on clause, breaks tabular alignment, and cannot be styled or
re-ordered per fact. The Slint surface of this product publishes none of
them; the NSH surface grew them one page at a time, and each one is a copy of
the pattern rather than a second owner of a fact.

The published fact is *one fact, one field*, and its single owner is the
page's own row model plus the shared widget primitives: a provider row owns
its name, its update time and its rule count as three fields; a rule row owns
its label, its hit count and its disabled word; a statistics row owns its
source, its last-hit payload and its page counter. `components/ui_widgets.rs`
is where those fields get their shared visual vocabulary (icon + text,
numeric chip, metric card), and `design_resources::IconSemantic` is the typed
glyph set a field may carry. A page renders each field as its own text node,
chip or metric card, so one fact has one place, one style and one order.

Three rules keep the shape:

* **a template is one fact** - a string literal with two or more
  interpolation holes and a `·`, `|` or `, ` separator carries several facts
  in one literal; each hole must be its own field instead;
* **a join is one kind** - joining a collection of different facts with `·`
  or `|` puts several facts on one line; the collection must be rendered row
  by row (a comma-joined list is one kind of fact repeated, and stays a list);
* **a separator is not content** - appending a bare separator to an
  accumulator (`+ " · "`, `push_str(" · ")`) is the glue operation itself.

A *diagnostic* payload is not a meta string. A raw log line, a protocol issue
line, a rule-match payload or a command output arrived as one opaque string
and is published verbatim: it is one fact with many words, not many facts in
one line. The exemption is structural, not a list of blessed files - the
glued operand must be one opaque field (`issue_line`, `rule_payload`, `raw`,
`notes`, `message`, ...) and never two or more distinct labelled facts
(`label`, `title`, `count`, `status`, ...). A numeric payload (an SVG path, a
coordinate pair) is exempt the same way: every hole is a number, so no fact
is being named. An identity key (`fn key`, a `test_id`) is exempt as well:
it is never rendered.

`ACCEPTED_META_STRINGS` records the meta lines the surface still publishes.
It is a ratchet, not an exemption list: an entry may only shrink, a stale
entry is reported for deletion, and any new line - in a new page or an old
one - is a finding at once.

Usage:
    python3 scripts/quality/nsh-meta-string-guard.py [--mode report|enforce]
    python3 scripts/quality/nsh-meta-string-guard.py --self-test
"""

from __future__ import annotations

import argparse
import collections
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
COMPONENTS = NSH / "components"

# The separators a generated template glues independent facts with. A comma
# counts only before a space, so an address list ("1.1.1.1, 8.8.8.8") stays
# one opaque value.
DOT = "·"
PIPE = "|"
COMMA = ", "

STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')
HOLE = re.compile(r"\{[^{}]*\}")
FORMAT_CALL = re.compile(r"\b(?:format|write|writeln)!\s*\(")
JOIN_CALL = re.compile(r"\.join\s*\(")
FUNCTION = re.compile(r"(?<![\w])(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-z_][\w]*)\s*(?:<[^>]*>)?\s*\(")
TEST_ID_CALL = re.compile(r"\.test_id\s*\(")
# A separator with no interpolation: the glue itself, not content.
BARE_SEPARATOR = re.compile(r"^[\s·|]*$")
# An opaque payload field: the whole value is one blob that arrived as one
# string (a log line, an issue line, a rule-match payload, a command output).
OPAQUE_FIELD = re.compile(
    r"\b(?:raw_lines?|issue_lines?|rule_payload|payloads?|messages?|reasons?|"
    r"notes?|outputs?|results?|errors?|failures?|issues?|logs?|chunks?|blobs?|"
    r"dumps?|texts?|lines?|stderr|stdout|raw|text|line|payload|message|reason|"
    r"note|output|result|error|failure|issue|log|chunk|blob|dump|trace|body)\b"
)
# A field that names one fact by itself. A name that is both opaque-sounding
# and fact-naming (an update's `detail`) is a fact, not a blob.
FACT_FIELD = re.compile(
    r"\b(?:label|title|name|count|state|status|kind|word|value|version|profile|"
    r"engine|type|target|address|port|number|size|latency|delay|bytes|total|"
    r"used|quota|metric|metrics|time|stamp|hash|schedule|updated|percent)\b"
)
NUMERIC_SPEC = re.compile(r"^[<^>]?[+\- ]?#?0?\d*(?:\.\d+)?$")
# The member a collection carries: `report.issue_lines()` is a collection of
# issue lines, `studio.ca_trust.notes` a collection of notes.
OPAQUE_MEMBER = re.compile(
    r"\b(?:issue_lines?|raw_lines?|log_lines?|payloads?|messages?|reasons?|"
    r"notes?|chunks?|blobs?|dumps?|stderr|stdout)\b"
)


def read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8")


def is_test_module(path: pathlib.Path) -> bool:
    """Whether a module renders no product line: it is a test body."""
    return path.stem.endswith("_tests") or path.stem == "tests"


def unescape(raw: str) -> str:
    """The literal as the reader sees it: escaped glyphs become characters."""
    return (
        raw.replace("\\u{00b7}", DOT)
        .replace("\\u{2192}", "→")
        .replace("\\u{2191}", "↑")
        .replace("\\u{2193}", "↓")
    )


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


def match_brace(source: str, opening: int) -> int:
    """Index of the `}` that closes the `{` at `opening`."""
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
        elif char == "{":
            depth += 1
        elif char == "}":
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


def separators_in(text: str) -> list[str]:
    """The glue separators one literal holds, in a stable order."""
    found = []
    if DOT in text:
        found.append(DOT)
    if PIPE in text:
        found.append(PIPE)
    if re.search(r",\s", text):
        found.append(COMMA)
    return found


def hole_name(hole: str) -> str:
    """The field a template hole names, without its format spec."""
    body = hole.strip("{}").strip()
    if ":" in body:
        body = body.split(":", 1)[0].strip()
    return body


def hole_spec(hole: str) -> str:
    """The format spec of a template hole, empty when it has none."""
    body = hole.strip("{}").strip()
    return body.split(":", 1)[1] if ":" in body else ""


def numeric_payload(holes: list[str]) -> bool:
    """Whether every hole is a number: a path, a coordinate, not a sentence."""
    specs = [hole_spec(hole) for hole in holes]
    return bool(specs) and all(
        spec and NUMERIC_SPEC.match(spec.replace("$", "")) for spec in specs
    )


def template_operands(arguments: list[str]) -> list[str]:
    """The expressions a template's holes stand for.

    A named hole names its own binding (`{title}` -> `title`); a positional
    hole (`{}`) takes the call's next argument, so `format!("{} · {}", a, b)`
    yields `a` and `b` and the analysis sees the real fields.
    """
    named: dict[str, str] = {}
    positional: list[str] = []
    for argument in arguments:
        if re.match(r"^[a-z_]\w*\s*=", argument):
            key, value = argument.split("=", 1)
            named[key.strip()] = value.strip()
        else:
            positional.append(argument)
    operands: list[str] = []
    position = 0
    for hole in HOLE.findall(unescape(arguments[0])):
        name = hole_name(hole)
        if name:
            operands.append(named.get(name, name))
        else:
            operands.append(positional[position] if position < len(positional) else "")
            position += 1
    return operands


def one_opaque_blob(operands: list[str]) -> bool:
    """Whether the glued values are one opaque payload and nothing else.

    One blob joined with a separator is one diagnostic line published
    verbatim. The test is structural: the opaque field must *be* the operand
    (a field path such as `report.issue_lines()`, `studio.notes`, `raw`), not
    a word inside a larger expression. A labelled fact beside a blob is two
    facts (`format!("{} · {}", store::tr("nav"), payload)`), and a field
    named like a fact (`detail` of an update) is a fact, not a blob.
    """
    if not operands:
        return False
    if any(FACT_FIELD.search(operand) for operand in operands):
        return False
    members = {opaque_member(operand) for operand in operands}
    return len(members) == 1 and None not in members


def opaque_member(operand: str) -> str | None:
    """The opaque field an operand is, or None when it is anything else."""
    text = operand.strip()
    # Strip the accessors that do not change what the value is.
    text = re.sub(r"\.(?:to_owned|to_string|clone|as_str|trim|trim_end|trim_start)\(\)", "", text)
    text = re.sub(r"\.(?:as_str|as_deref|unwrap_or_default|unwrap_or\([^()]*\))$", "", text)
    if not re.fullmatch(r"[A-Za-z_][\w.]*(?:\(\))?", text):
        return None
    match = OPAQUE_FIELD.search(text)
    return match.group(0) if match else None


def identity_spans(source: str) -> list[tuple[int, int]]:
    """The spans of the expressions that are never rendered as a line."""
    spans: list[tuple[int, int]] = []
    for match in TEST_ID_CALL.finditer(source):
        opening = source.index("(", match.end() - 1)
        closing = match_paren(source, opening)
        if closing > 0:
            spans.append((match.start(), closing))
    for match in FUNCTION.finditer(source):
        if match.group(1) != "key":
            continue
        opening = source.index("(", match.end() - 1)
        closing = match_paren(source, opening)
        body = source.find("{", closing)
        if body < 0:
            continue
        end = match_brace(source, body)
        if end > 0:
            spans.append((match.start(), end))
    return spans


def is_identity(spans: list[tuple[int, int]], position: int) -> bool:
    """Whether a position sits inside an identity expression."""
    return any(start <= position <= end for start, end in spans)


def enclosing_function(source: str, position: int) -> str:
    """The function a source position sits in."""
    name = "<file scope>"
    for match in FUNCTION.finditer(source, 0, position):
        name = match.group(1)
    return name


def line_of(source: str, position: int) -> int:
    """The one-based line a source position sits on."""
    return source.count("\n", 0, position) + 1


def join_receiver(source: str, position: int) -> str:
    """The expression a `.join(` at `position` joins.

    The receiver is the postfix expression before the call: a name, a field
    path, or a call chain (`report.issue_lines()`).
    """
    return expression_before(source, position)


def expression_before(source: str, position: int) -> str:
    """The postfix expression that ends at `position`.

    A name, a field path, or a call chain with balanced brackets
    (`interpolate(copy, &[("time", time)])`).
    """
    index = position - 1
    while index >= 0 and source[index].isspace():
        index -= 1
    end = index + 1
    while index >= 0:
        char = source[index]
        if char == ")":
            opening = source.rfind("(", 0, index)
            if opening < 0:
                break
            index = opening - 1
        elif char == "]":
            opening = source.rfind("[", 0, index)
            if opening < 0:
                break
            index = opening - 1
        elif char.isalnum() or char == "_":
            index -= 1
        elif char == ".":
            index -= 1
        else:
            break
    return source[index + 1 : end].strip()


def expression_after(source: str, position: int) -> str:
    """The postfix expression that starts at `position`."""
    index = position
    while index < len(source) and source[index].isspace():
        index += 1
    start = index
    while index < len(source):
        char = source[index]
        if char == "(":
            closing = match_paren(source, index)
            if closing < 0:
                break
            index = closing + 1
        elif char == "[":
            closing = source.find("]", index)
            if closing < 0:
                break
            index = closing + 1
        elif char.isalnum() or char == "_":
            index += 1
        elif char == ".":
            index += 1
        else:
            break
    return source[start:index].strip()


def template_findings(source: str, spans: list[tuple[int, int]]) -> list[tuple[str, int]]:
    """Every glued template in one source, with the line it sits on."""
    found: list[tuple[str, int]] = []
    for call in FORMAT_CALL.finditer(source):
        opening = source.index("(", call.end() - 1)
        closing = match_paren(source, opening)
        if closing < 0:
            continue
        arguments = split_args(source[opening + 1 : closing])
        if not arguments:
            continue
        literal = STRING.fullmatch(arguments[0])
        if literal is None:
            # The template is always a call's first argument; anything else
            # is a value being formatted, not a line being composed.
            continue
        text = unescape(literal.group(1))
        holes = HOLE.findall(text)
        separators = separators_in(text)
        if len(holes) < 2 or not separators:
            continue
        if numeric_payload(holes):
            continue
        if is_identity(spans, call.start()):
            continue
        operands = template_operands(arguments)
        if one_opaque_blob(operands):
            continue
        found.append((call.start(), line_of(source, call.start())))
    return found


def join_findings(source: str, spans: list[tuple[int, int]]) -> list[tuple[str, int]]:
    """Every joined collection of different facts in one source."""
    found: list[tuple[str, int]] = []
    for call in JOIN_CALL.finditer(source):
        opening = source.index("(", call.end() - 1)
        closing = match_paren(source, opening)
        if closing < 0:
            continue
        literal = STRING.fullmatch(source[opening + 1 : closing].strip())
        if literal is None:
            continue
        text = unescape(literal.group(1))
        separators = [sep for sep in separators_in(text) if sep in (DOT, PIPE)]
        if not separators:
            continue
        if is_identity(spans, call.start()):
            continue
        receiver = join_receiver(source, call.start())
        if OPAQUE_MEMBER.search(receiver):
            # One collection of one kind of diagnostic: joining it publishes
            # its lines, one blob after another.
            continue
        found.append((call.start(), line_of(source, call.start())))
    return found


def concat_findings(source: str, spans: list[tuple[int, int]]) -> list[tuple[str, int]]:
    """Every bare separator used as the glue of a concatenation."""
    found: list[tuple[str, int]] = []
    for literal in STRING.finditer(source):
        text = unescape(literal.group(1))
        if HOLE.search(text) or BARE_SEPARATOR.match(text) is None:
            continue
        if not separators_in(text):
            continue
        before = source[: literal.start()]
        after = source[literal.end() :]
        left = re.search(r"([A-Za-z_][\w.]*(?:\([^()]*\))?)\s*\+\s*$", before)
        right = re.match(r"\s*\+\s*&?([A-Za-z_][\w.]*)", after)
        if left is None and right is None:
            # A separator pushed onto an accumulator is the glue too.
            pushed = re.search(r"push_str\s*\(\s*$", before)
            if pushed is None:
                continue
        if is_identity(spans, literal.start()):
            continue
        operands = []
        if left:
            operands.append(left.group(1))
        if right:
            operands.append(right.group(1))
        if operands and one_opaque_blob(operands):
            continue
        found.append((literal.start(), line_of(source, literal.start())))
    return found


def module_findings(path: pathlib.Path) -> list[tuple[str, str, str, int, str]]:
    """(file, function, rule, line, expression) for every meta string."""
    source = mask_test_items(mask_comments(read(path)))
    relative = path.relative_to(ROOT).as_posix()
    spans = identity_spans(source)
    found: list[tuple[str, str, str, int, str]] = []
    for rule, sites in (
        ("template", template_findings(source, spans)),
        ("join", join_findings(source, spans)),
        ("concat", concat_findings(source, spans)),
    ):
        for position, line in sites:
            expression = " ".join(source[position : position + 160].split())
            if len(expression) > 120:
                expression = expression[:117] + "..."
            found.append(
                (
                    relative,
                    enclosing_function(source, position),
                    rule,
                    line,
                    expression,
                )
            )
    return found


def test_modules() -> set[pathlib.Path]:
    """Modules mounted only under `#[cfg(test)]`: they render no product line."""
    mounted: set[pathlib.Path] = set()
    for path in page_modules():
        raw = read(path)
        # The marker and the path are adjacent in every mount of this tree, so
        # one bounded window is enough and the scan stays linear.
        for marker in re.finditer(r"#\[cfg\(test\)\]", raw):
            window = raw[marker.start() : marker.start() + 300]
            for path_match in re.finditer(r'#\[path\s*=\s*"([^"]+)"\]', window):
                mounted.add((path.parent / path_match.group(1)).resolve())
    return mounted


def page_modules() -> list[pathlib.Path]:
    """Every NSH page and component module the surface renders from."""
    modules = sorted(PAGES.glob("*.rs")) + sorted(COMPONENTS.glob("*.rs"))
    return [
        path
        for path in modules
        if path.is_file() and not is_test_module(path)
    ]


def live_findings() -> list[tuple[str, str, str, int, str]]:
    """Every meta string the NSH surface still builds, tests excluded."""
    excluded = test_modules()
    found: list[tuple[str, str, str, int, str]] = []
    for path in page_modules():
        if path.resolve() in excluded:
            continue
        found.extend(module_findings(path))
    return found


def scan_once() -> tuple[list[tuple[str, str, str, int]], set[pathlib.Path]]:
    """The whole scan in one pass: the modules and their findings together."""
    excluded = test_modules()
    found: list[tuple[str, str, str, int]] = []
    for path in page_modules():
        if path.resolve() in excluded:
            continue
        found.extend(module_findings(path))
    return found, excluded

# The meta lines the surface still publishes when this guard was written.
# Keyed by (file, function, rule) with how many times it occurs and one line
# on why it is still one string. A ratchet, not an exemption list: an entry
# may only shrink, a stale entry is reported for deletion, and a line that is
# not listed here is a finding at once. The two entries in this stream's own
# files are pinned by mounted tests that assert the joined string, so the
# string stays until the test's owner splits it.
ACCEPTED_META_STRINGS: dict[tuple[str, str, str], tuple[int, str]] = {}


def covered(
    findings: list[tuple[str, str, str, int, str]],
) -> list[tuple[str, str, str, int, str]]:
    """The findings that no accepted entry covers."""
    seen: collections.Counter[tuple[str, str, str]] = collections.Counter()
    fresh: list[tuple[str, str, str, int, str]] = []
    for finding in findings:
        key = finding[:3]
        if seen[key] < ACCEPTED_META_STRINGS.get(key, (0, ""))[0]:
            seen[key] += 1
        else:
            fresh.append(finding)
    return fresh


def violations(
    findings: list[tuple[str, str, str, int, str]] | None = None,
) -> list[str]:
    """Every meta string that is not yet in the accepted inventory."""
    findings = live_findings() if findings is None else findings
    return [
        f"{file}:{line}: {function}: a meta string ({rule}) glues independent facts "
        f"into one line; render each fact as its own field, chip or column: {expression}"
        for file, function, rule, line, expression in covered(findings)
    ]


def stale_inventory(
    findings: list[tuple[str, str, str, int, str]] | None = None,
) -> list[str]:
    """Accepted entries that no longer occur: the inventory may only shrink."""
    findings = live_findings() if findings is None else findings
    live = collections.Counter(finding[:3] for finding in findings)
    notices: list[str] = []
    for key, (count, reason) in sorted(ACCEPTED_META_STRINGS.items()):
        if live[key] < count:
            notices.append(
                f"ACCEPTED_META_STRINGS entry {key[0]}:{key[1]} ({key[2]}) occurs "
                f"{live[key]} time(s) now, {count} recorded: {reason}; delete or "
                "tighten it so the list keeps shrinking"
            )
    return notices

class GuardSelfTest(unittest.TestCase):
    def findings(self, source: str) -> list[str]:
        with unittest.mock.patch(f"{__name__}.read", return_value=source):
            return [
                f"{rule}@{line}"
                for _file, _function, rule, line, _expression in module_findings(
                    PAGES / "planted.rs"
                )
            ]

    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(violations(), [])

    def test_a_glued_template_is_caught(self) -> None:
        planted = (
            "fn label(name: &str, count: usize) -> String {\n"
            '    format!("{name} · {count}")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_a_three_fact_template_is_caught(self) -> None:
        planted = (
            "fn label(name: &str, kind: &str, latency: &str) -> String {\n"
            '    format!("{name} · {kind} · {latency}")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_a_positional_template_resolves_its_facts(self) -> None:
        planted = (
            "fn label() -> String {\n"
            '    format!("{} · {}", store::tr("nav_rules"), count_copy())\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_a_pipe_template_is_caught(self) -> None:
        planted = (
            "fn label(a: &str, b: &str) -> String {\n"
            '    format!("{}|{}", a, b)\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_a_comma_template_is_caught(self) -> None:
        planted = (
            "fn label(a: &str, b: &str) -> String {\n"
            '    format!("{}, {}", a, b)\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_a_joined_collection_is_caught(self) -> None:
        planted = (
            "fn label(parts: &[String]) -> String {\n"
            '    parts.join(" · ")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["join@2"])

    def test_an_appended_separator_is_caught(self) -> None:
        planted = (
            "fn label(count: usize) -> String {\n"
            '    let mut summary = format!("{count}");\n'
            '    summary.push_str(" · ");\n'
            "    summary\n"
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["concat@3"])

    def test_a_separator_between_two_calls_is_caught(self) -> None:
        planted = (
            "fn label() -> String {\n"
            '    update_copy() + " · " + &count.to_string()\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["concat@2"])

    def test_a_labelled_fact_beside_a_payload_is_still_a_meta_string(self) -> None:
        planted = (
            "fn label(payload: &str) -> String {\n"
            '    format!("{} · {}", store::tr("nav_rules"), payload)\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), ["template@2"])

    def test_an_issue_line_join_is_not_a_meta_string(self) -> None:
        planted = (
            "fn report() -> String {\n"
            '    report.issue_lines().join(" · ")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_notes_join_is_not_a_meta_string(self) -> None:
        planted = (
            "fn trust() -> String {\n"
            '    studio.ca_trust.notes.join(" · ")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_numeric_payload_is_not_a_meta_string(self) -> None:
        planted = (
            "fn path(x: f32, y: f32) -> String {\n"
            '    format!(" C {x:.2} {y:.2}, {x:.2} {y:.2}")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_an_identity_key_is_not_a_meta_string(self) -> None:
        planted = (
            "impl Row {\n"
            "    fn key(&self) -> String {\n"
            '        self.items.join("|")\n'
            "    }\n"
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_test_id_is_not_a_meta_string(self) -> None:
        planted = (
            "fn row() -> impl IntoElement {\n"
            '    button().test_id(&format!("{}-{}", id, suffix))\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_comma_list_is_not_a_meta_string(self) -> None:
        planted = (
            "fn names(values: &[String]) -> String {\n"
            '    values.join(", ")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_single_fact_is_not_a_meta_string(self) -> None:
        planted = (
            "fn label(ms: u64) -> String {\n"
            '    format!("{ms} ms")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_newline_join_is_not_a_meta_string(self) -> None:
        planted = (
            "fn lines(values: &[String]) -> String {\n"
            '    values.join("\\n")\n'
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_commented_line_is_not_a_meta_string(self) -> None:
        planted = (
            "fn label(name: &str, count: usize) -> String {\n"
            '    // format!("{name} · {count}") was the old shape\n'
            "    name.to_owned()\n"
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_cfg_test_item_is_not_a_meta_string(self) -> None:
        planted = (
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    #[test]\n"
            "    fn joined() {\n"
            '        assert_eq!(format!("{a} · {b}"), "x · y");\n'
            "    }\n"
            "}\n"
        )
        self.assertEqual(self.findings(planted), [])

    def test_a_stale_inventory_entry_is_reported(self) -> None:
        """An acceptance whose line is gone must be deleted, not kept."""
        with unittest.mock.patch.dict(
            ACCEPTED_META_STRINGS,
            {("planted.rs", "gone", "template"): (1, "no longer rendered")},
        ):
            notices = stale_inventory()
        self.assertTrue(any("ACCEPTED_META_STRINGS" in notice for notice in notices), notices)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("enforce", "report"), default="enforce")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(GuardSelfTest)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        return 0 if result.wasSuccessful() else 1
    findings = live_findings()
    found = violations(findings)
    for item in found:
        print(f"NSH-006 [{args.mode}]: {item}")
    for notice in stale_inventory(findings):
        print(f"NSH-006 [notice]: {notice}")
    print(
        f"nsh meta string guard: findings={len(found)} "
        f"accepted={sum(count for count, _ in ACCEPTED_META_STRINGS.values())}"
    )
    return 1 if found and args.mode == "enforce" else 0

if __name__ == "__main__":
    sys.exit(main())
