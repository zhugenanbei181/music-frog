#!/usr/bin/env python3
"""Verify endpoint-only paint on a sealed, read-only synthetic GTK Connections page."""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

import capture_native_smoke as native
import native_interaction_smoke as interaction
import native_nsh_navigation_smoke as navigation
import native_rules_highlight_pixels as pixels
import native_rules_search_smoke as rules

EXAMPLE = "native_connections_highlight_fixture"
SOURCE = Path("crates/infiltrator-nsh/examples") / f"{EXAMPLE}.rs"
AUDIT = "native-connections-highlight-owner.audit"
AUDIT_HEADER = b"native-connections-highlight-fixture-v1\n"
DESTINATION = "Go to Connections"
PROMPT = "Search connections by domain, IP or process"
TARGET = "west.fixture.test:8443"
DECOYS = ("west.fixture.test:9443", "east.fixture.test:8443")
QUERY = " eST.FiXTUrE.TeST:8443 "
MARK = "est.fixture.test:8443"
PROCESS_ANCHOR = "privacy-probe"
HIDDEN_QUERY = " HiDDEN-FIXTURE-RULE "
HIDDEN_CUE = "sentinel"
TOP = 96
HASH = re.compile(r"[0-9a-f]{64}")
EXPECTED = {
    "actual-connections-search-control", "three-independent-unmarked-endpoints",
    "partial-endpoint-excludes-wrong-host-and-port", "confined-legible-endpoint-fill",
    "hidden-only-match-is-not-echoed-or-marked", "clear-restores-unmarked-endpoints",
    "synthetic-owner-read-and-zero-writes",
}


def audit_metrics(path):
    with path.open("rb") as stream:
        if stream.readline() != AUDIT_HEADER:
            raise ValueError("wrong Connections fixture audit header")
        reads = writes = 0
        for line in stream:
            if line == b"read\n":
                reads += 1
            elif line == b"write-rejected\n":
                writes += 1
            else:
                raise ValueError("unrecognized or partial Connections fixture audit entry")
    return {"snapshot_reads": reads, "write_attempts_rejected": writes}


def row_column(frame, field):
    left = max(0, field[0] - 25)
    return left, TOP, min(frame.width - 16, left + 536), frame.height - 8


def body_words(desktop, frame, field, *, full_width=False):
    box = row_column(frame, field)
    if full_width:
        box = (box[0], box[1], frame.width - 8, box[3])
    # A sparse scan keeps the card headline separate from the nearby
    # unavailable action and the rates. Block OCR merged those in GTK.
    png = rules.ocr_crop(frame, box, 3)
    return interaction.read_words(desktop.recognize(png, "11", "tsv"), box[:2], 3)


def line_box(line):
    return (min(word.x for word in line), min(word.y for word in line),
            max(word.x + word.w for word in line), max(word.y + word.h for word in line))


def literal_line(words, text):
    needle = f" {interaction.normalize(text)} "
    matches = [line for line in rules.line_words(words, TOP)
               if needle in f" {interaction.normalize(' '.join(w.text for w in line))} "]
    if len(matches) != 1:
        raise pixels.Unproven(f"no unique native row reading for {text}")
    return line_box(matches[0])


def glyphs(makebox, box, scale):
    left, top, right, bottom = box
    result = []
    for row in makebox.splitlines():
        fields = row.split()
        if len(fields) != 6:
            raise pixels.Unproven("ambiguous native endpoint glyph boxes")
        char, *coords = fields
        x0, y0, x1, y1, _ = map(int, coords)
        region = (left + x0 // scale, bottom - math.ceil(y1 / scale),
                  left + math.ceil(x1 / scale), bottom - y0 // scale)
        if not (left <= region[0] < region[2] <= right and top <= region[1] < region[3] <= bottom):
            raise pixels.Unproven("glyph was clipped outside the headline strip")
        result.append((char, region))
    return result


def unique_token(glyphs, token):
    hits = [glyphs[i:i + len(token)] for i in range(len(glyphs) - len(token) + 1)
            if "".join(char for char, _ in glyphs[i:i + len(token)]).casefold() == token.casefold()]
    if len(hits) != 1:
        raise pixels.Unproven(f"no unique glyph registration for {token}")
    return [bounds for _, bounds in hits[0]]


def bounds(boxes):
    return (min(box[0] for box in boxes), min(box[1] for box in boxes),
            max(box[2] for box in boxes), max(box[3] for box in boxes))


def headline_boxes(endpoint_glyphs):
    target = bounds(endpoint_glyphs[1:])
    x0, y0, x1, y1 = endpoint_glyphs[0]
    # Downscaling OCR boxes can make the first matching glyph and the
    # preceding unmatching `w` overlap. Register only exclusive `w` ink;
    # the original measurement still covers all matching glyph boxes.
    left = (x0, y0, min(x1, target[0]), y1)
    if left[0] >= left[2]:
        raise pixels.Unproven("the preceding glyph has no independent painted region")
    return target, left


def reference(desktop, frame, field):
    words = body_words(desktop, frame, field)
    x0, y0, x1, y1 = literal_line(words, TARGET)
    roi = row_column(frame, field)
    strip = (max(roi[0], x0 - 4), max(roi[1], y0 - 3), min(roi[2], x1 + 5), min(roi[3], y1 + 3))
    line = glyphs(desktop.recognize(rules.ocr_crop(frame, strip, 4), "7", "makebox"), strip, 4)
    whole = unique_token(line, TARGET)
    right = bounds(unique_token(line, PROCESS_ANCHOR))
    target, left = headline_boxes(whole)
    crop = frame.crop(target)
    bg, count = pixels.dominant(crop)
    if (count <= crop.width * crop.height / 2
            or pixels.dominant(frame.crop(left))[0] != bg
            or pixels.dominant(frame.crop(right))[0] != bg):
        raise pixels.Unproven("original fragment and unmatching neighbours did not share neutral paint")
    return pixels.Reference(frame, target, (left, right), bg,
                            tuple(literal_line(words, label) for label in DECOYS))


def no_hidden_echo(words):
    # Search contains only the middle of the withheld value. The sentinel
    # cannot appear as an echo of what the user typed into the input.
    return not any(HIDDEN_CUE in interaction.normalize(word.text).split() for word in words)


def passed(cells):
    if len(cells) != len(native.VIEWPORTS) or {c.get("viewport") for c in cells} != set(native.VIEWPORTS):
        return False
    for cell in cells:
        checks = cell.get("checks", [])
        audit = cell.get("synthetic_owner_audit", {})
        if (tuple(cell.get("geometry", ())) != native.VIEWPORTS[cell["viewport"]]
                or len(checks) != len(EXPECTED)
                or {c["step"] for c in checks} != EXPECTED
                or any(c["status"] != "observed" for c in checks)
                or any(not HASH.fullmatch(c.get("frame_sha256") or "")
                       for c in checks if c["step"] != "synthetic-owner-read-and-zero-writes")
                or audit.get("snapshot_reads", 0) < 1 or audit.get("write_attempts_rejected") != 0):
            return False
    return True


def replay(viewport, desktop):
    cell = {"viewport": viewport, "inputs": [], "checks": []}
    size = native.VIEWPORTS[viewport]
    state = {}

    def record(step, fn):
        try:
            facts = fn() or {}
        except interaction.NotObserved as error:
            cell["checks"].append({"step": step, "status": "not-observed", "detail": str(error),
                                   "frame_sha256": desktop.last_frame_sha256})
            return False
        cell["checks"].append({"step": step, "status": "observed", **facts,
                               "frame_sha256": desktop.last_frame_sha256})
        return True

    def observe(action, detail):
        why = None
        def check():
            nonlocal why
            try:
                with desktop.frame() as frame:
                    return action(frame.convert("RGB"))
            except pixels.Unproven as error:
                why = str(error)
                return None
        try:
            return desktop.wait(check, detail)
        except interaction.NotObserved as error:
            raise interaction.NotObserved(f"{error}; {why}" if why else str(error)) from error

    def scroll(direction):
        # A wheel on the page gutter, never a click on a connection action.
        desktop.input("mousemove", "--window", desktop.window, str(size[0] - 20), str(size[1] - 28))
        desktop.input("click", "--repeat", "10", "5" if direction == "bottom" else "4")
        cell["inputs"].append({"wheel": direction})
        time.sleep(0.3)

    def locate_field():
        def visible():
            words = desktop.see()
            exact = list(interaction.matching_spans(words, PROMPT))
            if len(exact) == 1:
                x0, y0, x1, y1 = line_box(exact[0])
                return x0 - 4, y0 - 4, min(size[0] - 20, max(x0 + 244, x1 + 4)), y1 + 5
            # The stock GTK prompt can be dim. Anchor to the painted totals
            # and lift contrast on narrow text-only strips, not the whole page.
            totals = list(interaction.matching_spans(words, "Total upload"))
            if len(totals) == 1:
                x0, y0, *_ = line_box(totals[0])
                for gap in (28, 24, 32, 36, 20, 40):
                    box = (x0 + 6, y0 + gap, min(size[0] - 20, x0 + 377), y0 + gap + 21)
                    if navigation.read_query(desktop, box, PROMPT):
                        return box
            return None
        return desktop.wait(visible, "the actual Connections search placeholder")

    def enter():
        desktop.resize(viewport)
        with desktop.frame() as frame:
            if frame.size != size:
                raise interaction.NotObserved("painted viewport is not the requested window size")
            cell["geometry"] = frame.size
        desktop.visible(navigation.OVERVIEW_MARKERS, (navigation.TITLE,))
        desktop.input("key", "--clearmodifiers", "ctrl+k")
        cell["inputs"].append({"key": "ctrl+k"})
        desktop.wait(lambda: navigation.dialog_readback(desktop), "painted page-navigation modal")
        desktop.type_chars(DESTINATION)
        cell["inputs"].append({"synthetic_text": DESTINATION})
        point = desktop.wait(lambda: navigation.filtered_result(navigation.dialog_readback(desktop), DESTINATION),
                             "Connections destination below its query")
        desktop.click(point)
        cell["inputs"].append({"click": DESTINATION, "xy": point})
        desktop.visible(("Active connections", "Total upload"), (navigation.TITLE,))
        state["field"] = locate_field()
        return {"input_text_strip": state["field"]}

    def initial():
        scroll("bottom")
        ref = observe(lambda frame: reference(desktop, frame, state["field"]),
                      "three independent endpoint rows and the original neutral glyph strip")
        state["reference"] = ref
        return {"observed_endpoints": [TARGET, *DECOYS], "fragment_box": ref.target,
                "unmarked_background_rgb": ref.background}

    def edit(was, query):
        scroll("top")
        box = state["field"]
        desktop.wait(lambda: navigation.read_query(desktop, box, was), "the original local search input returned")
        left, top, right, bottom = box
        point = ((left + right) // 2, (top + bottom) // 2)
        desktop.click(point)
        cell["inputs"].append({"click": "Connections search", "xy": point})
        desktop.text(query)
        cell["inputs"].append({"synthetic_search": query})
        desktop.wait(lambda: navigation.read_query(desktop, box, query or PROMPT), "the actual query is painted")

    def narrowed():
        edit(PROMPT, QUERY)
        desktop.visible(("Showing 1 of 3 connections",))
        scroll("bottom")
        def check(frame):
            pixels.narrowed(frame, state["reference"], TOP)
            return {"visible_count": [1, 3], "wrong_host_and_port_paint_absent": True}
        return observe(check, "both independently recognized nonmatching endpoints disappear")

    def highlighted():
        def check(frame):
            result = pixels.highlighted(frame, state["reference"], TOP)
            # The shared geometry helper does not read text; the literal above
            # and `reference` identify the actual Connections glyphs it samples.
            result["matched_fragment"] = MARK
            return result
        return observe(check, "only the endpoint glyph substring has a legible matching fill")

    def hidden_only():
        edit(QUERY, HIDDEN_QUERY)
        desktop.visible(("Showing 1 of 3 connections",))
        scroll("bottom")
        def check(frame):
            ref = state["reference"]
            pixels.narrowed(frame, ref, TOP)
            restored = pixels.restored(frame, ref, TOP)
            if not no_hidden_echo(body_words(desktop, frame, state["field"], full_width=True)):
                raise pixels.Unproven("the withheld rule sentinel appeared in the body")
            return {**restored, "withheld_sentinel_not_painted": True, "visible_count": [1, 3]}
        return observe(check, "metadata keeps the same row without highlighting or echoing its payload")

    def cleared():
        edit(HIDDEN_QUERY, "")
        scroll("bottom")
        def check(frame):
            words = body_words(desktop, frame, state["field"])
            for endpoint in (TARGET, *DECOYS):
                literal_line(words, endpoint)
            return pixels.restored(frame, state["reference"], TOP)
        return observe(check, "keyboard clear restores all three rows and identical unmarked fragment pixels")

    steps = zip(("actual-connections-search-control", "three-independent-unmarked-endpoints",
                 "partial-endpoint-excludes-wrong-host-and-port", "confined-legible-endpoint-fill",
                 "hidden-only-match-is-not-echoed-or-marked", "clear-restores-unmarked-endpoints"),
                (enter, initial, narrowed, highlighted, hidden_only, cleared))
    for name, fn in steps:
        if not record(name, fn):
            break
    return cell


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True, help="exact clean checkout that built the named test example")
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--fixture-binary", required=True, type=Path)
    parser.add_argument("--fixture-sha256", required=True)
    parser.add_argument("--mihomo", required=True, type=Path, help="locked asset; staged gate permits only -v")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--observe-timeout", type=float, default=12)
    args = parser.parse_args(argv)
    if (not sys.platform.startswith("linux") or not 0 < args.observe_timeout <= 60
            or HASH.fullmatch(args.fixture_sha256) is None):
        parser.error("requires Linux, timeout in (0, 60], and a full fixture SHA-256")

    root, binary, kernel, out = (p.resolve() for p in (args.checkout, args.fixture_binary, args.mihomo, args.out))
    driver = Path(__file__).resolve()
    channel_source = driver.with_name("native_x11_channel.c")
    recipes = [driver, channel_source, *(Path(m.__file__) for m in (native, interaction, navigation, pixels, rules))]
    digest = native.product_build.digest
    try:
        interaction.require_physical_loopback()
        if binary.name != EXAMPLE or digest(binary) != args.fixture_sha256:
            raise ValueError("use the exact named synthetic example, not an ordinary product binary")
        source_hash = digest(root / SOURCE)
        asset = interaction.locked_asset(kernel, root)
        tool_hashes = {p.name: digest(p) for p in recipes}
        with tempfile.TemporaryDirectory(prefix="native-connections-highlight-") as temp:
            work = Path(temp)
            env = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, env, root)
            if not native.product_tree_clean(env, root):
                raise ValueError("fixture source checkout is dirty")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=env["PATH"]):
                    raise ValueError(f"required offline tool is missing: {tool}")
            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env,
                           preexec_fn=seal, check=True, timeout=8)
            out.mkdir(parents=True, mode=0o700, exist_ok=False)
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(channel_source), "-o", str(channel)], env, timeout=30)
            fixture = interaction.stage_product(
                {"binary_path": binary, "binary_sha256": args.fixture_sha256, "working_directory": root},
                kernel, work / "bin", asset["sha256"],
            )
            cells = []
            with native.private_xvfb(work, out, env) as (xenv, port):
                for viewport in native.VIEWPORTS:
                    case = out / viewport
                    case.mkdir(mode=0o700)
                    cell = {"viewport": viewport, "checks": []}
                    try:
                        with native.native_product_window("nsh-connections-fixture", fixture, work / viewport,
                                                          case, xenv, port, channel, seal) as app:
                            process, window, app_env, _ = app
                            desktop = interaction.Desktop(process, window, xenv, args.observe_timeout)
                            cell = replay(viewport, desktop)
                        audit = audit_metrics(Path(app_env["MIHOMO_HOME"]) / AUDIT)
                        cell["synthetic_owner_audit"] = audit
                        ok = audit["snapshot_reads"] > 0 and audit["write_attempts_rejected"] == 0
                        cell["checks"].append({"step": "synthetic-owner-read-and-zero-writes",
                                               "status": "observed" if ok else "not-observed"})
                    except (OSError, ValueError, subprocess.SubprocessError, interaction.NotObserved) as error:
                        cell["checks"].append({"step": "fixture-window-or-audit", "status": "not-observed",
                                               "detail": str(error)})
                    cells.append(cell)
            if (digest(binary) != args.fixture_sha256 or digest(fixture["binary_path"]) != args.fixture_sha256
                    or digest(root / SOURCE) != source_hash or native.checked_sha(args.sha, env, root) != tree
                    or not native.product_tree_clean(env, root) or {p.name: digest(p) for p in recipes} != tool_hashes):
                raise ValueError("checkout, fixture executable or runner tools changed during verification")
        success = passed(cells)
        result = {"kind": "test-only-native-nsh-connections-highlight", "real_linux_gtk_and_xtest": True,
                  "real_product_owner": False, "certifies_parity": False, "system_ime_verified": False,
                  "scope": "three no-network synthetic connections; endpoint ink, hidden-only match, clear",
                  "fixture_commit": args.sha, "fixture_tree": tree, "fixture_source_sha256": source_hash,
                  "fixture_binary_sha256": args.fixture_sha256, "tool_sha256": tool_hashes, "mihomo": asset,
                  "viewport_sizes": native.VIEWPORTS, "observations": cells, "success": success}
        receipt = out / "native-nsh-connections-highlight.json"
        receipt.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"{len(cells)} test-only native GTK cells: {receipt} (not product-owner or parity certification)")
        return 0 if success else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native Connections fixture refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
