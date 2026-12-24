#!/usr/bin/env python3
"""NSH-013: a list page's card is the page's frame and its list scrolls inside.

Logs, rules and connections are list pages in the NSH desktop shell. Their one
card used to be as tall as the rows it happened to hold, so a short log left
most of the page as empty ground under the card, and the whole page scrolled
instead of the list. The space-utilization judge measures exactly that: the
logs frame was 32.7% empty ground against the 4% a framed page may leave.

The system is one published fact plus one shared owner, all of it in
`crates/infiltrator-nsh/src/components/page_body.rs`:

* the shell publishes the page body's usable height once, from the page body
  it laid out (the desktop layout has already taken the title bar, the
  navigation strip and the dock band off), so no page measures the window;
* a list page asks the shared card owner for the `page-body` height mode
  (`CardHeight::PageBody`, a typed mode, never a bool);
* the list rows live in the shared list body (`list_body`), the one owner of
  the in-card scroll, so a page cannot mount a bare scroll for its list.

The rules are structural, not per-file: the vocabulary may only be declared
in the owner, so a fourth list page cannot grow its own copy of the card, the
list body or the height publication - it is held to the same owner the
moment it is listed below.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import unittest
import unittest.mock

ROOT = pathlib.Path(__file__).resolve().parents[2]
NSH = ROOT / "crates/infiltrator-nsh/src"
PAGES = NSH / "pages"
OWNER = NSH / "components/page_body.rs"

# The list pages of the shell, by the viewport each one publishes. The capture
# host and the mounted tests find these ids, so the guard reads the same names
# the product does.
LIST_PAGES = {
    "logs": "log-viewport",
    "rules": "rules-viewport",
    "connections": "connections-viewport",
}

# What the shared owner must declare exactly once. A second declaration is a
# second source of truth, wherever it grows.
OWNER_DECLARATIONS = {
    "the card height mode": re.compile(r"\benum\s+CardHeight\b"),
    "the list body": re.compile(r"\bfn\s+list_body\b"),
    "the list card": re.compile(r"\bfn\s+list_card\b"),
    "the page body": re.compile(r"\bfn\s+page_body_frame\b"),
    "the page body height": re.compile(r"\bfn\s+page_body_height\b"),
    "the page body height publication": re.compile(r"global::<PageBodyHeight>"),
    "the page body height writer": re.compile(r"\bsignal\.set\(PageBodyHeight"),
}

# The shared vocabulary, by what a second copy would mean. Any file but the
# owner declaring one of these is a page growing its own copy. The patterns
# are anchored on the declaration, so a call into the owner
# (`page_body_frame()`) is not a copy of it.
SHARED_VOCABULARY = {
    "the card height mode": re.compile(r"\benum\s+CardHeight\b"),
    "the list body": re.compile(r"\bfn\s+list_body\b"),
    "the list card": re.compile(r"\bfn\s+list_card\b"),
    "the page body": re.compile(r"\bfn\s+page_body_frame\b"),
    "the page body height": re.compile(r"\bfn\s+page_body_height\b"),
    "the page body height publication": re.compile(r"\bPageBodyHeight\b"),
}

PAGE_BODY_ROOT = re.compile(r"\bpage_body_frame\s*\(\s*\)")
CARD_PAGE_BODY = re.compile(r"\blist_card\s*\(\s*CardHeight::PageBody\s*\)")
CARD_CONTENT = re.compile(r"\blist_card\s*\(\s*CardHeight::Content\s*\)")
BARE_SCROLL = re.compile(r"(?<!\w)scroll\s*\(\s*\)")
WINDOW_READ = re.compile(r"(?<!\w)window\s*\(\s*\)")
LAYOUT_HEIGHT = re.compile(r"\bbounds\s*\.\s*size\s*\.\s*height\b")
# The shared list body, mounted with the viewport's own id.
LIST_BODY_CALL = re.compile(r"\blist_body\s*\(\s*\"[A-Za-z0-9_-]+\"\s*\)")
# The shared list body, mounted with any id (a helper's parameter).
LIST_BODY_ANY = re.compile(r"\blist_body\s*\(")
# The viewport id the list body publishes.
VIEWPORT_ID = re.compile(r"\blist_body\s*\(\s*\"([A-Za-z0-9_-]+)\"\s*\)")
# The viewport id a page hands to a helper that mounts the list body.
HANDED_VIEWPORT = re.compile(
    r"\b([A-Za-z0-9_]+)\s*\(\s*\"([A-Za-z0-9_-]+)\"\s*,",
)
# A helper that mounts the list body with an id it was handed: the viewport
# reaches the shared list body through the helper's parameter.
LIST_BODY_THROUGH_HELPER = re.compile(
    r"\bfn\s+[A-Za-z0-9_]+\s*\([^)]*&'static\s+str[^)]*\)[^{]*\{[^{]*?"
    r"\blist_body\s*\(",
    re.DOTALL,
)


def mask_rust_comments(source: str) -> str:
    """Blank `//` and nested `/* */` comments, keeping strings as code."""
    result: list[str] = []
    index = 0
    depth = 0
    while index < len(source):
        pair = source[index : index + 2]
        if depth == 0 and pair == "//":
            end = source.find("\n", index)
            index = len(source) if end == -1 else end
        elif pair == "/*":
            depth += 1
            index += 2
        elif depth and pair == "*/":
            depth -= 1
            index += 2
        elif depth:
            index += 1
        else:
            result.append(source[index])
            index += 1
    return "".join(result)


def strip_test_module(source: str) -> str:
    """Drop the `#[cfg(test)] mod tests { .. }` block of a file.

    A unit test may exercise the owner's publication as often as it likes; the
    rule is about the shipped code, which must declare each fact once.
    """
    marker = source.find("#[cfg(test)]")
    if marker == -1:
        return source
    brace = source.find("{", marker)
    if brace == -1:
        return source
    depth = 0
    for index in range(brace, len(source)):
        if source[index] == "{":
            depth += 1
        elif source[index] == "}":
            depth -= 1
            if depth == 0:
                return source[:marker] + source[index + 1 :]
    return source[:marker]


def relative(path: pathlib.Path) -> str:
    """The path as the tree names it, whether it lives under the repo or not."""
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def owner_findings(owner: str) -> list[str]:
    """The owner declares the whole vocabulary exactly once."""
    found: list[str] = []
    shipped = strip_test_module(mask_rust_comments(owner))
    for label, pattern in OWNER_DECLARATIONS.items():
        count = len(pattern.findall(shipped))
        if count != 1:
            found.append(
                f"{relative(OWNER)}: {label} is declared {count} times; "
                "the shared owner declares it exactly once"
            )
    return found


def viewport_findings(name: str, viewport: str, page: str) -> list[str]:
    """The list viewport must be the shared list body's own element.

    The viewport id may be named where the list body is mounted (the page's
    own call) or handed to a helper that mounts it (a pane per tab). Either
    way the id must reach `list_body`: a viewport that reaches a bare scroll
    is a page that owns its own scrolling.
    """
    found: list[str] = []
    where = f"{relative(PAGES)}/{name}.rs"
    if f'"{viewport}"' not in page:
        found.append(f"{where}: the list viewport {viewport} is missing")
        return found
    mounted = re.search(rf"\blist_body\s*\(\s*\"{viewport}\"\s*\)", page)
    handed = LIST_BODY_THROUGH_HELPER.search(page)
    if not mounted and not handed:
        found.append(
            f"{where}: the list viewport {viewport} does not live in the shared "
            "list body"
        )
    return found


def list_page_findings(name: str, viewport: str, page: str) -> list[str]:
    """The list-page rules over one page's masked source."""
    found: list[str] = []
    where = f"{relative(PAGES)}/{name}.rs"
    if not PAGE_BODY_ROOT.search(page):
        found.append(
            f"{where}: the page does not paint in the shared page body; "
            "page_body_frame() owns the page gutter and the height publication"
        )
    if not CARD_PAGE_BODY.search(page):
        mode = "content" if CARD_CONTENT.search(page) else "none"
        found.append(
            f"{where}: its list card is in the {mode} height mode instead of "
            "filling the page body"
        )
    found.extend(viewport_findings(name, viewport, page))
    if BARE_SCROLL.search(page):
        found.append(
            f"{where}: the page mounts a bare scroll; the shared list body owns "
            "a list's scrolling"
        )
    if WINDOW_READ.search(page):
        found.append(
            f"{where}: the page reads the window; the shell publishes the page "
            "body's height once"
        )
    if LAYOUT_HEIGHT.search(page):
        found.append(
            f"{where}: the page measures a layout height; the shell publishes "
            "the page body's height once"
        )
    return found


def helper_bodies(text: str) -> dict[str, str]:
    """The body of every `fn` a file declares, by its name.

    A page may mount the shared list body through a helper of its own (a
    pane per tab). Reading the helper's own body is what tells the id apart
    from an unrelated call with a string argument.
    """
    bodies: dict[str, str] = {}
    for match in re.finditer(r"\bfn\s+([A-Za-z0-9_]+)\s*\(", text):
        name = match.group(1)
        brace = text.find("{", match.end())
        if brace == -1:
            continue
        depth = 0
        for index in range(brace, len(text)):
            if text[index] == "{":
                depth += 1
            elif text[index] == "}":
                depth -= 1
                if depth == 0:
                    bodies.setdefault(name, text[brace : index + 1])
                    break
    return bodies


def list_pages(nsh: pathlib.Path) -> dict[str, str]:
    """The shell's list pages, by the viewport each one publishes.

    A page is a list page because it mounts the shared list body: the owner
    is what makes it one. The viewport it publishes is the id that reaches
    the list body, whether the page mounts the body itself or hands the id
    to a helper of its own that does.
    """
    pages: dict[str, str] = {}
    for path in sorted((nsh / "pages").rglob("*.rs")):
        text = mask_rust_comments(path.read_text(encoding="utf-8"))
        viewport = VIEWPORT_ID.search(text)
        if viewport is not None:
            pages[path.stem] = viewport.group(1)
            continue
        bodies = helper_bodies(text)
        for helper, body in bodies.items():
            if not LIST_BODY_ANY.search(body):
                continue
            for name, id_text in HANDED_VIEWPORT.findall(text):
                if name == helper:
                    pages[path.stem] = id_text
                    break
            if path.stem in pages:
                break
    return pages


def violations(nsh: pathlib.Path = NSH) -> list[str]:
    """Every list-page finding of one NSH source tree."""
    owner = nsh / "components/page_body.rs"
    if not owner.is_file():
        return [f"{relative(owner)}: the shared page body owner is missing"]
    found = owner_findings(owner.read_text(encoding="utf-8"))
    for path in sorted(nsh.rglob("*.rs")):
        if path == owner:
            continue
        text = mask_rust_comments(path.read_text(encoding="utf-8"))
        for label, pattern in SHARED_VOCABULARY.items():
            if pattern.search(text):
                found.append(
                    f"{relative(path)}: a second copy of {label}; "
                    f"{relative(OWNER)} owns it"
                )
    pages = list_pages(nsh)
    for name in LIST_PAGES:
        page = nsh / "pages" / f"{name}.rs"
        if not page.is_file():
            found.append(f"{relative(page)}: the list page is missing")
        elif name not in pages:
            found.append(
                f"{relative(page)}: the list page no longer mounts the shared list "
                "body; list_body() is the one owner of a list's scrolling"
            )
    for name, viewport in sorted(pages.items()):
        page = nsh / "pages" / f"{name}.rs"
        found.extend(
            list_page_findings(
                name, viewport, mask_rust_comments(page.read_text(encoding="utf-8"))
            )
        )
    return found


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


class GuardSelfTest(unittest.TestCase):
    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(violations(), [])

    def test_a_content_card_on_a_list_page_is_caught(self) -> None:
        page = (PAGES / "logs.rs").read_text(encoding="utf-8")
        planted = page.replace("list_card(CardHeight::PageBody)", "list_card(CardHeight::Content)")
        found = violations_with(planted, PAGES / "logs.rs")
        self.assertTrue(any("content height mode" in item for item in found), found)

    def test_a_bare_scroll_on_a_list_page_is_caught(self) -> None:
        page = (PAGES / "rules.rs").read_text(encoding="utf-8")
        planted = page.replace(
            "page_body_frame()",
            "page_body_frame().child(scroll())",
            1,
        )
        found = violations_with(planted, PAGES / "rules.rs")
        self.assertTrue(any("bare scroll" in item for item in found), found)

    def test_a_list_page_without_the_shared_list_body_is_caught(self) -> None:
        page = (PAGES / "logs.rs").read_text(encoding="utf-8")
        planted = page.replace(
            'list_body("log-viewport")',
            'view().test_id("log-viewport")',
        )
        found = violations_with(planted, PAGES / "logs.rs")
        self.assertTrue(
            any("no longer mounts the shared list body" in item for item in found), found
        )

    def test_a_viewport_reaching_only_a_bare_scroll_is_caught(self) -> None:
        page = (PAGES / "logs.rs").read_text(encoding="utf-8")
        planted = page.replace(
            'list_body("log-viewport")',
            'scroll().test_id("log-viewport")',
        )
        found = violations_with(planted, PAGES / "logs.rs")
        self.assertTrue(
            any("no longer mounts the shared list body" in item for item in found), found
        )

    def test_a_page_that_reads_the_window_is_caught(self) -> None:
        page = (PAGES / "connections.rs").read_text(encoding="utf-8")
        planted = page.replace(
            "page_body_frame().child(",
            "page_body_frame().h(window().height.0).child(",
        )
        found = violations_with(planted, PAGES / "connections.rs")
        self.assertTrue(any("reads the window" in item for item in found), found)

    def test_a_page_that_measures_a_layout_height_is_caught(self) -> None:
        page = (PAGES / "connections.rs").read_text(encoding="utf-8")
        planted = page.replace(
            "page_body_frame().child(",
            "page_body_frame()\n            .on_layout(|bounds: &Bounds<Points>| { let _ = bounds.size.height; })\n            .child(",
        )
        found = violations_with(planted, PAGES / "connections.rs")
        self.assertTrue(any("measures a layout height" in item for item in found), found)

    def test_a_page_outside_the_shared_page_body_is_caught(self) -> None:
        page = (PAGES / "logs.rs").read_text(encoding="utf-8")
        planted = page.replace("page_body_frame()", "view().flex_1()", 1)
        found = violations_with(planted, PAGES / "logs.rs")
        self.assertTrue(
            any("does not paint in the shared page body" in item for item in found), found
        )

    def test_a_fourth_list_page_cannot_grow_its_own_list_body(self) -> None:
        # Any page that declares the vocabulary is caught, not only the three
        # list pages: the owner is the only place it may live.
        planted = "fn list_body(id: &str) -> impl IntoElement { scroll().test_id(id) }\n"
        found = violations_with(planted, PAGES / "dns.rs")
        self.assertTrue(any("second copy of the list body" in item for item in found), found)

    def test_a_fourth_list_page_cannot_grow_its_own_card_mode(self) -> None:
        planted = "enum CardHeight { Content, PageBody }\n"
        found = violations_with(planted, PAGES / "dns.rs")
        self.assertTrue(any("second copy of the card height mode" in item for item in found), found)

    def test_a_second_page_body_height_publisher_is_caught(self) -> None:
        planted = "fn height() { global::<PageBodyHeight>().set(PageBodyHeight(1.0)); }\n"
        found = violations_with(planted, PAGES / "rules.rs")
        self.assertTrue(
            any("second copy of the page body height publication" in item for item in found),
            found,
        )

    def test_the_owner_must_declare_each_fact_once(self) -> None:
        owner = OWNER.read_text(encoding="utf-8")
        planted = owner.replace(
            "pub(crate) fn list_body",
            "pub(crate) fn list_body_again",
            1,
        )
        found = violations_with(planted, OWNER)
        self.assertTrue(any("is declared 0 times" in item for item in found), found)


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
        print(f"NSH-013 [{args.mode}]: {item}")
    print(f"nsh list page guard: findings={len(found)}")
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
