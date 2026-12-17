#!/usr/bin/env python3
"""Replay Rules search on test-only Linux GTK with a fixed, synthetic owner.

Unlike the production-window smoke, this can observe loaded result rows without
starting a Core. It proves rendered filtering, with an optional exact-substring
pixel check, not source/controller behavior or parity. The fixture refuses every
owner command.
"""
from __future__ import annotations

import argparse
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageOps

import capture_native_smoke as native
import native_interaction_smoke as interaction
import native_rules_highlight_pixels as pixels

EXAMPLE = "native_rules_search_fixture"
EXAMPLE_SOURCE = Path("crates/infiltrator-nsh/examples") / f"{EXAMPLE}.rs"
AUDIT_NAME = "native-rules-search-owner.audit"
AUDIT_HEADER = "native-rules-search-fixture-v1"
ROWS = ("juniper", "redwood", "willow")
MATCH = "No-ReSoLvE"
NO_MATCH = "stonewall"
SEARCH_LABEL = "Search rules by expression, type or target"
EMPTY_LABEL = "No rules match"
EXPECTED_CHECKS = {
    "actual-rules-search-control",
    "three-rules-in-original-order",
    "query-shows-only-original-third-rule",
    "query-shows-explicit-no-match",
    "actual-clear-restores-original-order",
    "synthetic-owner-read-and-zero-writes",
}
HIGHLIGHT_CHECKS = EXPECTED_CHECKS | {
    "unfiltered-fragment-has-neutral-background",
    "matching-fragment-has-confined-fill-and-legible-ink",
    "clear-restores-exact-unmarked-fragment-pixels",
}


def line_words(words, top=0):
    lines = {}
    for word in words:
        if word.center[1] >= top:
            lines.setdefault(word.line, []).append(word)
    return sorted((sorted(line, key=lambda word: word.x) for line in lines.values()),
                  key=lambda line: min(word.y for word in line))


def row_order(words, top):
    """Read original on-screen row order; commas can stay inside an OCR word."""
    found = []
    for line in line_words(words, top):
        tokens = interaction.normalize(" ".join(w.text for w in line)).split()
        found.extend(token for token in tokens if token in ROWS)
    return tuple(found)


def rule_column(size, field):
    width, height = size
    # Anchor the column to the field's actual painted position. The right
    # row buttons cause full-window OCR to skip real text at 720px.
    left = max(0, field[0] - 11)
    return left, field[3] + 11, min(width - 20, left + 448), height - 8


def ocr_crop(frame, box, scale):
    image = ImageOps.invert(ImageOps.autocontrast(frame.crop(box).convert("L")))
    raw = io.BytesIO()
    image.resize((image.width * scale, image.height * scale), Image.Resampling.LANCZOS).save(raw, format="PNG")
    return raw.getvalue()


def rule_words(desktop, frame, field):
    box = rule_column(frame.size, field)
    scale = 3
    return interaction.read_words(desktop.recognize(ocr_crop(frame, box, scale), "6", "tsv"), box[:2], scale)


def read_rule_body(desktop, field):
    with desktop.frame() as frame:
        return rule_words(desktop, frame, field)


def fragment_reference(desktop, frame, field):
    target = interaction.normalize(pixels.EXPRESSION)
    box = rule_column(frame.size, field)
    lines = [(interaction.normalize(" ".join(word.text for word in line)), line)
             for line in line_words(rule_words(desktop, frame, field), box[1])]
    matches = [line for contents, line in lines if target in contents]
    if len(matches) != 1:
        raise pixels.Unproven("the unique original Rule was not readable in the unfiltered native body")
    line = matches[0]
    strip = (box[0], max(box[1], min(w.y for w in line) - 3),
             min(box[2], max(w.x + w.w for w in line) + 4),
             min(box[3], max(w.y + w.h for w in line) + 3))
    scale = 4
    makebox = desktop.recognize(ocr_crop(frame, strip, scale), "7", "makebox")
    decoys = []
    for marker in ROWS[:-1]:
        matching = [line for contents, line in lines if marker in contents.split()]
        if len(matching) != 1:
            raise pixels.Unproven(f"could not locate independent baseline paint for {marker}")
        bounds = matching[0]
        decoys.append((min(w.x for w in bounds), min(w.y for w in bounds),
                       max(w.x + w.w for w in bounds), max(w.y + w.h for w in bounds)))
    return pixels.reference(frame, pixels.glyph_boxes(makebox, strip, scale), decoys)


def audit_metrics(file):
    with file.open(encoding="utf-8") as stream:
        if stream.readline().rstrip("\n") != AUDIT_HEADER:
            raise ValueError("wrong owner audit header; this is not the test fixture")
        reads = writes = 0
        for event in stream:
            if event == "read\n":
                reads += 1
            elif event == "write-rejected\n":
                writes += 1
            else:
                raise ValueError("unrecognized or partial synthetic owner audit entry")
    return {"snapshot_reads": reads, "write_attempts_rejected": writes}


def cell_passed(cell, check_highlight=False):
    checks = cell["checks"]
    host = cell.get("synthetic_owner_audit", {})
    expected = HIGHLIGHT_CHECKS if check_highlight else EXPECTED_CHECKS
    return (len(checks) == len(expected)
            and {check["step"] for check in checks} == expected
            and all(check["status"] == "observed" for check in checks)
            and host.get("snapshot_reads", 0) > 0 and host.get("write_attempts_rejected") == 0)


def input_location(desktop):
    def locate():
        words = desktop.see()
        labels = list(interaction.matching_spans(words, SEARCH_LABEL))
        if len(labels) != 1:
            return None
        prompts = [chunk for chunk in interaction.matching_spans(words, "Search rules")
                   if chunk[0].y > labels[0][0].y + 11]
        if len(prompts) != 1:
            return None
        word = prompts[0][0]
        return (word.x - 4, word.y - 3, word.x + 182, word.y + word.h + 6), word.center[1]
    return desktop.wait(locate, "distinct visible Rules field label and prompt")


def scroll(desktop, geometry, direction):
    width, height = geometry
    desktop.input("mousemove", "--window", desktop.window, str(width * 2 // 3), str(height - 42))
    desktop.input("click", "--repeat", "8", "5" if direction == "bottom" else "4")
    time.sleep(0.35)  # allow the actual viewport, not the old canvas, to settle


def replay(viewport, desktop, check_highlight=False):
    result = {"viewport": viewport, "inputs": [], "checks": []}
    geometry = native.VIEWPORTS[viewport]

    def record(step, action):
        try:
            detail = action() or {}
        except interaction.NotObserved as error:
            result["checks"].append({"step": step, "status": "not-observed", "detail": str(error),
                                     "frame_sha256": desktop.last_frame_sha256})
            return False
        result["checks"].append({"step": step, "status": "observed", **detail,
                                 "frame_sha256": desktop.last_frame_sha256})
        return True

    field = {}

    def enter_rules():
        # Use a labelled sidebar rather than assuming a coordinate for an icon.
        # The Rules controls themselves are used at the tested window size.
        desktop.resize("standard")
        _, nav = desktop.find(("Rules",), "nav")
        desktop.click(nav)
        result["inputs"].append({"click": "Rules", "xy": nav})
        if viewport == "compact":
            desktop.resize(viewport)
        desktop.visible(("Rules List", SEARCH_LABEL))
        box, center_y = input_location(desktop)
        field.update(box=box, center_y=center_y)
        return {"geometry": geometry}

    def rows_are(expected):
        scroll(desktop, geometry, "bottom")
        result["inputs"].append({"wheel": "bottom"})
        desktop.wait(lambda: row_order(read_rule_body(desktop, field["box"]), field["box"][3]) == expected,
                     f"real Rules body rows in order: {', '.join(expected)}")
        return {"visible_rows": expected}

    def edit(value):
        box = field["box"]
        desktop.click((box[0] + 110, field["center_y"]))
        desktop.text(value)
        result["inputs"].append({"local_search_draft": value})
        desktop.wait(lambda: interaction.normalize(desktop.field_text(box)) == interaction.normalize(value),
                     f"native Rules field contains only {value}")

    def matched(reference=None):
        edit(pixels.QUERY if check_highlight else MATCH)
        if reference is None:
            return rows_are((ROWS[-1],))
        scroll(desktop, geometry, "bottom")
        result["inputs"].append({"wheel": "bottom"})

        def witness(frame):
            # A highlighted substring can upset whole-line OCR. Register
            # unchanged neighbouring words and check independent nonmatches.
            pixels.narrowed(frame, reference, field["box"][3])
            remaining = row_order(rule_words(desktop, frame, field["box"]), field["box"][3])
            if any(marker in remaining for marker in ROWS[:-1]):
                raise pixels.Unproven("a nonmatching Rules row remains visible")
            return {"visible_rows": [ROWS[-1]], "witness": "original neighbour pixels and absent decoy paint"}

        return observe_frame(witness, "original third Rule only with both nonmatching rows absent")

    def empty():
        # Re-focus the known input after browsing rows. This scenario tests
        # data narrowing and clearing, not incidental focus across scrolling.
        edit(NO_MATCH)
        scroll(desktop, geometry, "bottom")
        result["inputs"].append({"wheel": "bottom"})
        def seen():
            words = read_rule_body(desktop, field["box"])
            if row_order(words, field["box"][3]):
                return False
            phrase = interaction.normalize(EMPTY_LABEL)
            return any(phrase in interaction.normalize(" ".join(w.text for w in line))
                       for line in line_words(words, field["box"][3]))
        desktop.wait(seen, "explicit no-match notice with no synthetic rule rows")
        return {"visible_rows": []}

    def restored():
        # Tight OCR strip of the one Clear next to the search input; do not
        # click a similarly translated control in any other Rules region.
        box = field["box"]
        width = geometry[0]
        strip = (width - 77, box[1] - 3, width - 15, box[3] + 2)
        desktop.wait(lambda: interaction.normalize(desktop.field_text(strip)) == "clear",
                     "actual Clear button in the search row")
        point = ((strip[0] + strip[2]) // 2, field["center_y"])
        desktop.click(point)
        result["inputs"].append({"click": "Clear search draft", "xy": point})
        desktop.wait(lambda: "search rules" in interaction.normalize(desktop.field_text(box)),
                     "local search prompt returns after Clear")
        return rows_are(ROWS)

    def observe_frame(action, description):
        reason = None

        def valid():
            nonlocal reason
            try:
                with desktop.frame() as frame:
                    return action(frame.convert("RGB"))
            except pixels.Unproven as error:
                reason = str(error)
                return None

        try:
            return desktop.wait(valid, description)
        except interaction.NotObserved as error:
            raise interaction.NotObserved(f"{error}; {reason}" if reason else str(error)) from error

    def with_highlight():
        reference = None

        def unfiltered():
            nonlocal reference
            reference = observe_frame(lambda frame: fragment_reference(desktop, frame, field["box"]),
                                      "original glyph-identified fixture substring")
            return {"matched_fragment": pixels.FRAGMENT, "target_box": reference.target,
                    "background_rgb": reference.background}

        record("unfiltered-fragment-has-neutral-background", unfiltered)
        record("query-shows-explicit-no-match", empty)
        narrowed = record("query-shows-only-original-third-rule", lambda: matched(reference))
        phase = "matching-fragment-has-confined-fill-and-legible-ink"
        result["highlight_probe_attempted"] = reference is not None and narrowed
        if result["highlight_probe_attempted"]:
            record(phase, lambda: observe_frame(lambda frame: pixels.highlighted(frame, reference, field["box"][3]),
                                                "visible confined highlight on the original matching glyphs"))
        else:
            result["checks"].append({"step": phase, "status": "not-observed",
                                     "detail": "could not establish the original and filtered rule markers"})
        recovered = record("actual-clear-restores-original-order", restored)
        reset = "clear-restores-exact-unmarked-fragment-pixels"
        if reference is not None and recovered:
            record(reset, lambda: observe_frame(lambda frame: pixels.restored(frame, reference, field["box"][3]),
                                                "Clear restores the original matching fragment pixels"))
        else:
            result["checks"].append({"step": reset, "status": "not-observed",
                                     "detail": "could not establish the original and restored rule markers"})

    if record("actual-rules-search-control", enter_rules) and record("three-rules-in-original-order", lambda: rows_are(ROWS)):
        if check_highlight:
            with_highlight()
        elif record("query-shows-only-original-third-rule", matched) and record("query-shows-explicit-no-match", empty):
            record("actual-clear-restores-original-order", restored)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True, help="exact clean checkout that built the test example")
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--fixture-binary", required=True, type=Path)
    parser.add_argument("--fixture-sha256", required=True, help="independently recorded SHA-256 from the example build")
    parser.add_argument("--mihomo", required=True, type=Path, help="repository-pinned asset, gated to -v only")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--observe-timeout", type=float, default=12)
    parser.add_argument("--check-highlight", action="store_true",
                        help="also require confined native fill and contrasting glyphs on the exact matching fragment")
    args = parser.parse_args(argv)
    if not sys.platform.startswith("linux") or not 0 < args.observe_timeout <= 60:
        parser.error("requires Linux and an observation timeout greater than 0 and at most 60 seconds")

    root, binary, kernel, out = (p.resolve() for p in (args.checkout, args.fixture_binary, args.mihomo, args.out))
    script_root = Path(__file__).resolve().parent
    digest = native.product_build.digest
    try:
        interaction.require_physical_loopback()
        if binary.name != EXAMPLE or digest(binary) != args.fixture_sha256:
            raise ValueError("use the matching build of the named test-only example, never a production binary")
        fixture_source = digest(root / EXAMPLE_SOURCE)
        asset = interaction.locked_asset(kernel, root)
        with tempfile.TemporaryDirectory(prefix="native-rules-fixture-") as scratch:
            work = Path(scratch)
            env = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, env, root)
            if native.run(["git", "status", "--porcelain", "--untracked-files=normal"], env, cwd=root).stdout:
                raise ValueError("the example source checkout is dirty")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=env["PATH"]):
                    raise ValueError(f"required offline tool is missing: {tool}")
            out.mkdir(parents=True, mode=0o700, exist_ok=False)
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(script_root / "native_x11_channel.c"), "-o", str(channel)], env, timeout=30)
            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env,
                           preexec_fn=seal, check=True, timeout=8)
            fixture = interaction.stage_product({"binary_path": binary, "binary_sha256": args.fixture_sha256,
                                                 "working_directory": root}, kernel, work / "bin", asset["sha256"])
            cells = []
            with native.private_xvfb(work, out, env) as (xenv, port):
                for viewport in native.VIEWPORTS:
                    case = out / viewport
                    case.mkdir(mode=0o700)
                    cell = {"viewport": viewport, "inputs": [], "checks": []}
                    try:
                        with native.native_product_window("nsh-rules-fixture", fixture, work / viewport,
                                                          case, xenv, port, channel, seal) as app:
                            process, window, app_env, _ = app
                            desktop = interaction.Desktop(process, window, xenv, args.observe_timeout)
                            cell = replay(viewport, desktop, args.check_highlight)
                        # After child shutdown, no append can race this read.
                        host = audit_metrics(Path(app_env["MIHOMO_HOME"]) / AUDIT_NAME)
                        cell["synthetic_owner_audit"] = host
                        good = host["snapshot_reads"] > 0 and host["write_attempts_rejected"] == 0
                        cell["checks"].append({"step": "synthetic-owner-read-and-zero-writes",
                                               "status": "observed" if good else "not-observed"})
                    except (OSError, ValueError, subprocess.SubprocessError, interaction.NotObserved) as error:
                        cell["checks"].append({"step": "fixture-window-or-audit", "status": "not-observed",
                                               "detail": str(error)})
                    cells.append(cell)
            if (digest(binary) != args.fixture_sha256 or digest(root / EXAMPLE_SOURCE) != fixture_source
                    or native.checked_sha(args.sha, env, root) != tree
                    or not native.product_tree_clean(env, root)):
                raise ValueError("fixture source or executable changed during verification")
        passed = len(cells) == len(native.VIEWPORTS) and all(cell_passed(cell, args.check_highlight) for cell in cells)
        result = {
            "kind": "test-only-native-synthetic-rules-search",
            "real_linux_gtk_and_xtest": True,
            "real_product_owner": False,
            "highlight_tested": False,
            "certifies_parity": False,
            "scope": "Three synthetic loaded Rules, local search narrowing, no-match, and clear; no Core start",
            "fixture_commit": args.sha,
            "fixture_tree": tree,
            "fixture_source_sha256": fixture_source,
            "fixture_binary_sha256": args.fixture_sha256,
            "tool_sha256": {p.name: digest(p) for p in (Path(__file__), Path(interaction.__file__),
                                                        Path(native.__file__), script_root / "native_x11_channel.c")},
            "mihomo": asset,
            "viewport_sizes": native.VIEWPORTS,
            "observations": cells,
            "success": passed,
        }
        if args.check_highlight:
            result["kind"] = "test-only-native-synthetic-rules-highlight"
            result["scope"] += "; glyph-local fill/ink and exact unmarked pixel restoration"
            result["highlight_requested"] = True
            result["highlight_tested"] = len(cells) == len(native.VIEWPORTS) and all(
                cell.get("highlight_probe_attempted", False) for cell in cells)
            result["highlight_observed"] = passed
            result["tool_sha256"][Path(pixels.__file__).name] = digest(Path(pixels.__file__))
            receipt = out / "native-rules-highlight.json"
        else:
            receipt = out / "native-rules-search.json"
        receipt.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"{len(cells)} test-only native GTK cells: {receipt} (not product-owner or parity certification)")
        return 0 if passed else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native Rules fixture refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
