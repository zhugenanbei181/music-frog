#!/usr/bin/env python3
"""Replay NSH desktop navigation on the existing read-only GTK Rules fixture.

This test-only replay uses a private authenticated X server with a sealed
product process. It observes window input and paint, not a real Core, product
owner, system IME or cross-platform parity. The runner saves no screenshots.
"""
from __future__ import annotations

import argparse
import io
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import ImageOps

import capture_native_smoke as native
import native_interaction_smoke as interaction
import native_rules_search_smoke as rules_fixture

TITLE = "Page navigation"
SEARCH = "Search pages"
LOG_MARKERS = ("Search logs", "Regex filter")
OVERVIEW_MARKERS = ("Overview", "Kernel Management")
NEEDED = {
    "cold-window-shortcut",
    "keyboard-query-and-filter",
    "keyboard-logs-body",
    "back-to-overview",
    "pointer-rules-body",
    "rules-input-keeps-ctrl-k",
    "synthetic-owner-read-and-zero-writes",
}
HASH = re.compile(r"[0-9a-f]{64}")


def dialog_box(size):
    """The page-search panel is taller than the import runner's crop."""
    width, height = size
    crop_w, crop_h = min(width, 530), min(height, 428)
    x, y = (width - crop_w) // 2, (height - crop_h) // 2
    return x, y, x + crop_w, y + crop_h


def query_bounds(words, size):
    """Anchor the strip below the painted title and inside the outlined input.

    Sparse-page OCR treats the large focus border as a graphic. At 1× GDK
    scale, the actual input ink starts ~40 px below and 12 px to the right of
    the title. Crop inside the outline; prove the field text separately and
    never let a result or the dimmed toolbar count as input.
    """
    titles = list(interaction.matching_spans(words, TITLE))
    if len(titles) != 1:
        return None
    title = titles[0][0]
    left, top = title.x + 8, title.y + 34
    box = (left, top, left + 224, top + 23)
    if box[2] > size[0] or box[3] > size[1]:
        return None
    return box


def toolbar_bounds(words):
    """Calibrate the real Search button before keyboard focus adds its rim."""
    matches = [line for line in interaction.matching_spans(words, SEARCH)
               if all(word.center[1] < 44 for word in line)]
    if len(matches) != 1:
        return None
    words = matches[0]
    return (min(word.x for word in words) - 3, min(word.y for word in words) - 4,
            max(word.x + word.w for word in words) + 3, max(word.y + word.h for word in words) + 5)


def dialog_readback(desktop):
    """Read a modal's results and dedicated input strip from the same frame."""
    with desktop.frame() as frame:
        region = dialog_box(frame.size)
        png = rules_fixture.ocr_crop(frame, region, 3)
        words = interaction.read_words(desktop.recognize(png, "11", "tsv"), region[:2], 3)
        box = query_bounds(words, frame.size)
        if box is None:
            return None
        line = ImageOps.invert(ImageOps.autocontrast(frame.crop(box).convert("L")))
        line = ImageOps.expand(line.resize((line.width * 4, line.height * 4)), 16, 255)
        strip = io.BytesIO()
        line.save(strip, format="PNG")
    return words, box, desktop.recognize(strip.getvalue(), "7")


def result_words(words, box):
    """A phrase typed into the query itself is not a result."""
    return [word for word in words if word.y >= box[3]]


def result_point(words, box, label):
    found = interaction.find_one(result_words(words, box), (label,))
    return found[1] if found else None


def filtered_result(readback, label):
    if readback is not None:
        words, box, typed = readback
        if (interaction.normalize(typed) == interaction.normalize(label)
                and not any(interaction.matching_spans(result_words(words, box), "Go to Profiles"))):
            return result_point(words, box, label)
    return None


def read_query(desktop, box, expected):
    return interaction.normalize(desktop.field_text(box)) == interaction.normalize(expected)


def rules_tab_box(field):
    # The selected tab is white on an accent fill. Read its inner line
    # instead of asking sparse page OCR to segment the highlighted controls.
    left, top = field[:2]
    return left, top - 76, left + 70, top - 54


def willow_row(words, top):
    """Identify the original third row from unhighlighted neighbours.

    The blue match fill inverts the glyph polarity of `willow`. The rest of
    its line has the fixture's unique RULE-SET / FORWARD / no-resolve tuple.
    Decoy rule types or names are a failure, including a partially read row.
    """
    rows = []
    for line in rules_fixture.line_words(words, top):
        contents = interaction.normalize(" ".join(word.text for word in line))
        if (re.match(r"domain(?: |$)", contents)
                or any(name in contents.split() for name in rules_fixture.ROWS[:-1])):
            return None
        if contents.startswith("rule set "):
            rows.append(contents)
    if len(rows) == 1 and rows[0].endswith(" forward no resolve"):
        return rows[0]
    return None


def cell_passed(cell):
    checks = cell.get("checks", [])
    host = cell.get("synthetic_owner_audit", {})
    return (cell.get("viewport") in native.VIEWPORTS
            and tuple(cell.get("geometry", ())) == native.VIEWPORTS[cell["viewport"]]
            and len(checks) == len(NEEDED)
            and {step["step"] for step in checks} == NEEDED
            and all(step["status"] == "observed" for step in checks)
            and all(isinstance(step.get("frame_sha256"), str) and HASH.fullmatch(step["frame_sha256"])
                    for step in checks if step["step"] != "synthetic-owner-read-and-zero-writes")
            and host.get("snapshot_reads", 0) > 0
            and host.get("write_attempts_rejected") == 0)


def passed_both(cells):
    return (len(cells) == len(native.VIEWPORTS)
            and {cell.get("viewport") for cell in cells} == set(native.VIEWPORTS)
            and all(cell_passed(cell) for cell in cells))


def replay(viewport, desktop):
    cell = {"viewport": viewport, "inputs": [], "checks": []}
    size = native.VIEWPORTS[viewport]
    state = {}

    def record(step, observe):
        try:
            facts = observe() or {}
        except interaction.NotObserved as error:
            cell["checks"].append({"step": step, "status": "not-observed", "detail": str(error),
                                   "frame_sha256": desktop.last_frame_sha256})
            return False
        cell["checks"].append({"step": step, "status": "observed", **facts,
                               "frame_sha256": desktop.last_frame_sha256})
        return True

    def key(*keys):
        desktop.input("key", "--clearmodifiers", "--delay", "70", *keys)
        cell["inputs"].extend({"key": key} for key in keys)

    def click(label, point):
        desktop.click(point)
        cell["inputs"].append({"click": label, "xy": point})

    def type_chars(text):
        desktop.type_chars(text)
        cell["inputs"].append({"synthetic_text": text})

    def open_panel():
        def locate():
            readback = dialog_readback(desktop)
            if readback is not None:
                words, box, prompt = readback
                if (interaction.normalize(prompt) == interaction.normalize(SEARCH)
                        and result_point(words, box, "Go to Profiles")
                        and result_point(words, box, "Go to Rules")):
                    return box
            return None
        return desktop.wait(locate, "the page-search title, native field, and two original destination rows")

    def filtered(label):
        return desktop.wait(lambda: filtered_result(dialog_readback(desktop), label),
                            f"typed {label!r} and its visible filtered row below the query")

    def cold_open():
        desktop.resize(viewport)
        with desktop.frame() as frame:
            if frame.size != size:
                raise interaction.NotObserved("painted window did not have the requested size")
            cell["geometry"] = frame.size
        desktop.visible(OVERVIEW_MARKERS, (TITLE, *LOG_MARKERS))
        state["opener"] = desktop.wait(lambda: toolbar_bounds(desktop.see()), "a unique cold Search pages button")
        # No click or Tab before the window's shortcut. A single app-level
        # focus belongs to Desktop; it does not focus any widget.
        key("ctrl+k")
        return {"query_box": open_panel(), "initial_visible_results": ["Go to Profiles", "Go to Rules"]}

    def logs_query():
        # Do not focus or click the query. This proves automatic focus is
        # useful in the real GTK dialog, not merely an accessible label.
        type_chars("Go to Logs")
        filtered("Go to Logs")
        return {"query": "Go to Logs", "visible_result": "Go to Logs"}

    def logs_body():
        key("Tab", "Return")
        desktop.visible(LOG_MARKERS, (TITLE,))
        return {"body_markers": LOG_MARKERS}

    def overview_back():
        key("alt+Left")
        desktop.visible(OVERVIEW_MARKERS, (TITLE, *LOG_MARKERS))
        box = state["opener"]
        # The returned-to button has a bright focus rim; full-page OCR
        # omits it. Re-read the exact bounds measured in this same window.
        desktop.wait(lambda: read_query(desktop, box, SEARCH), "the original Search pages button on Overview")
        return {"body_markers": OVERVIEW_MARKERS, "toolbar_label_box": box}

    def rules_body():
        left, top, right, bottom = state["opener"]
        click(SEARCH, ((left + right) // 2, (top + bottom) // 2))
        open_panel()
        type_chars("Go to Rules")
        point = filtered("Go to Rules")
        click("Go to Rules", point)
        desktop.visible(("Rules List", rules_fixture.SEARCH_LABEL), (TITLE,))
        state["rules"], state["rules_y"] = rules_fixture.input_location(desktop)
        return {"body_markers": ("Rules List", rules_fixture.SEARCH_LABEL),
                "rules_field_box": state["rules"]}

    def focused_rules():
        box = state["rules"]
        click("Rules search field", (box[0] + 80, state["rules_y"]))
        type_chars("will")
        desktop.wait(lambda: read_query(desktop, box, "will"), "the actual Rules field contains 'will'")
        key("ctrl+k")
        # Do not refocus after the chord, not even by clicking the query.
        # A stolen key would type 'ow' into the wrong panel or nowhere.
        type_chars("ow")
        desktop.wait(lambda: read_query(desktop, box, "willow"), "the same Rules field now contains 'willow'")
        desktop.visible((rules_fixture.SEARCH_LABEL,), (TITLE,))
        tab = rules_tab_box(box)
        desktop.wait(lambda: read_query(desktop, tab, "Rules List"), "the selected Rules List tab remains painted")
        rules_fixture.scroll(desktop, size, "bottom")
        cell["inputs"].append({"wheel": "bottom"})
        row = desktop.wait(lambda: willow_row(rules_fixture.read_rule_body(desktop, box), box[3]),
                           "only the original synthetic Willow rule is painted, outside the input strip")
        return {"pre_shortcut_query": "will", "rules_query": "willow", "palette_visible": False,
                "visible_rules": ["willow"], "rule_row_ocr": row}

    steps = (
        ("cold-window-shortcut", cold_open),
        ("keyboard-query-and-filter", logs_query),
        ("keyboard-logs-body", logs_body),
        ("back-to-overview", overview_back),
        ("pointer-rules-body", rules_body),
        ("rules-input-keeps-ctrl-k", focused_rules),
    )
    for name, step in steps:
        if not record(name, step):
            break
    return cell


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--fixture-binary", required=True, type=Path)
    parser.add_argument("--fixture-sha256", required=True)
    parser.add_argument("--mihomo", required=True, type=Path, help="staged pinned executable; gated to -v only")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--observe-timeout", type=float, default=12)
    args = parser.parse_args(argv)
    if (not sys.platform.startswith("linux") or not 0 < args.observe_timeout <= 60
            or HASH.fullmatch(args.fixture_sha256) is None):
        parser.error("requires Linux, a timeout in (0, 60], and a full fixture SHA-256")

    root, binary, kernel, out = (p.resolve() for p in (args.checkout, args.fixture_binary, args.mihomo, args.out))
    digest = native.product_build.digest
    recipe = Path(__file__).resolve().parent
    try:
        interaction.require_physical_loopback()
        if binary.name != rules_fixture.EXAMPLE or digest(binary) != args.fixture_sha256:
            raise ValueError("use the exact named test example, not the ordinary product binary")
        source_digest = digest(root / rules_fixture.EXAMPLE_SOURCE)
        asset = interaction.locked_asset(kernel, root)
        with tempfile.TemporaryDirectory(prefix="native-nsh-navigation-") as scratch:
            work = Path(scratch)
            env = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, env, root)
            if not native.product_tree_clean(env, root):
                raise ValueError("the test example checkout is dirty")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=env["PATH"]):
                    raise ValueError(f"required offline tool is missing: {tool}")

            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env,
                           preexec_fn=seal, check=True, timeout=8)
            out.mkdir(parents=True, mode=0o700, exist_ok=False)
            channel_source = recipe / "native_x11_channel.c"
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(channel_source), "-o", str(channel)], env, timeout=30)
            staged = interaction.stage_product(
                {"binary_path": binary, "binary_sha256": args.fixture_sha256, "working_directory": root},
                kernel, work / "bin", asset["sha256"],
            )
            cells = []
            with native.private_xvfb(work, out, env) as (xenv, port):
                for viewport in native.VIEWPORTS:
                    case = out / viewport
                    case.mkdir(mode=0o700)
                    cell = {"viewport": viewport, "inputs": [], "checks": []}
                    try:
                        with native.native_product_window("nsh-navigation-fixture", staged, work / viewport, case,
                                                          xenv, port, channel, seal) as app:
                            process, window, app_env, _ = app
                            desktop = interaction.Desktop(process, window, xenv, args.observe_timeout)
                            cell = replay(viewport, desktop)
                        # The child is stopped. A later write cannot race this read.
                        audit = rules_fixture.audit_metrics(Path(app_env["MIHOMO_HOME"]) / rules_fixture.AUDIT_NAME)
                        cell["synthetic_owner_audit"] = audit
                        good = audit["snapshot_reads"] > 0 and audit["write_attempts_rejected"] == 0
                        cell["checks"].append({"step": "synthetic-owner-read-and-zero-writes",
                                               "status": "observed" if good else "not-observed"})
                    except (OSError, ValueError, subprocess.SubprocessError, interaction.NotObserved) as error:
                        cell["checks"].append({"step": "fixture-window-or-audit", "status": "not-observed",
                                               "detail": str(error)})
                    cells.append(cell)

            if (native.checked_sha(args.sha, env, root) != tree or not native.product_tree_clean(env, root)
                    or digest(root / rules_fixture.EXAMPLE_SOURCE) != source_digest
                    or digest(binary) != args.fixture_sha256 or digest(staged["binary_path"]) != args.fixture_sha256):
                raise ValueError("the checkout, fixture source or executable changed during verification")
        success = passed_both(cells)
        receipt = {
            "kind": "test-only-native-nsh-navigation",
            "real_linux_gtk_and_xtest": True,
            "real_product_owner": False,
            "system_ime_verified": False,
            "certifies_parity": False,
            "scope": "GTK window shortcut, typed local navigation, and ordinary Rules input; no Core",
            "fixture_commit": args.sha,
            "fixture_tree": tree,
            "fixture_source_sha256": source_digest,
            "fixture_binary_sha256": args.fixture_sha256,
            "tool_sha256": {p.name: digest(p) for p in (Path(__file__), Path(interaction.__file__),
                            Path(native.__file__), Path(rules_fixture.__file__), channel_source)},
            "mihomo": asset,
            "viewport_sizes": native.VIEWPORTS,
            "observations": cells,
            "success": success,
        }
        report = out / "native-nsh-navigation.json"
        report.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        print(f"{len(cells)} test-only native GTK cells: {report} (no product-owner or parity certification)")
        return 0 if success else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native NSH navigation fixture refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
