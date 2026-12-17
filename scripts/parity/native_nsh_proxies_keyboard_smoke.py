#!/usr/bin/env python3
"""GTK/XTEST keyboard smoke for one synthetic proxy member; no live Core."""

import argparse
import io
import json
import mmap
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageOps

import capture_native_smoke as native
import native_interaction_smoke as interaction
import native_nsh_navigation_smoke as navigation
import native_rules_search_smoke as rules_ocr

EXAMPLE = "native_proxies_keyboard_fixture"
SOURCE = Path("crates/infiltrator-nsh/examples") / f"{EXAMPLE}.rs"
AUDIT = "native-proxies-keyboard-owner.audit"
HEADER = "native-proxies-keyboard-fixture-v1"
FIXTURE_TAGS = (f"{HEADER}\n".encode(), b"NSH test-only Proxies keyboard fixture",
                b"com.musicfrog.test.native-proxies-keyboard")
TRANSITIONS = ("select birch 7 8", "pin birch 11 12", "unpin birch 12 13")
HASH = re.compile(r"[0-9a-f]{64}")
PROMPT = "Search groups or nodes"
ROUTE = "Go to Proxies"
NAMES = ("Alder fixture", "Birch fixture")
NEEDED = {
    "keyboard-opens-real-proxies-with-ready-order",
    "actual-member-filter-typed",
    "keyboard-selects-birch-and-reads-back",
    "next-tab-pins-and-reorders-birch",
    "same-enter-unpins-and-restores-order",
    "next-tab-opens-local-details",
    "same-enter-closes-local-details",
    "exact-owner-ledger-no-other-intents",
}


def parse_audit(text):
    header, *lines = text.splitlines()
    if header != HEADER or not text.endswith("\n"):
        raise ValueError("unknown or incomplete synthetic owner ledger")
    reads = [0, 0, 0, 0]
    writes, rejected = [], 0
    for line in lines:
        phase = len(writes)
        if line == f"read {phase}":
            reads[phase] += 1
        elif line == "reject":
            rejected += 1
        elif phase < len(TRANSITIONS) and line == TRANSITIONS[phase] and reads[phase] > 0:
            writes.append(line)
        else:
            raise ValueError("unexpected or out-of-order synthetic owner ledger event")
    return {"reads_by_snapshot": reads, "accepted_synthetic_intents": writes, "rejected_intents": rejected}


def read_audit(path):
    return parse_audit(path.read_text(encoding="ascii"))


def phase_observed(audit, phase):
    reads = audit.get("reads_by_snapshot", ())
    return (audit.get("rejected_intents") == 0
            and audit.get("accepted_synthetic_intents") == list(TRANSITIONS[:phase])
            and len(reads) == len(TRANSITIONS) + 1
            and all(count > 0 for count in reads[:phase + 1]))


def verify_fixture_bytes(path, expected, digest):
    if (path.is_symlink() or not path.is_file() or path.name != EXAMPLE
            or not HASH.fullmatch(expected) or digest(path) != expected):
        raise ValueError("use the exact named test-only example, not a product binary")
    # A renamed ordinary ELF is not even a candidate. Independently pin the
    # clean example source and its real build output before invoking the runner.
    with path.open("rb") as fh:
        if fh.read(4) != b"\x7fELF":
            raise ValueError("the fixture is not a Linux ELF")
        with mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as binary:
            if any(binary.find(tag) < 0 for tag in FIXTURE_TAGS):
                raise ValueError("the executable lacks the test-only Proxies fixture markers")


def dark_body_ocr(frame, box, scale):
    """Keep neutral text ink distinct from the dark theme's blue selection."""
    red, green, blue = frame.crop(box).convert("RGB").split()
    neutral = ImageChops.darker(red, ImageChops.darker(green, blue))
    # The selected and unselected backgrounds must both be neutralized.
    # Luminance inversion alone joins the blue button edge to its real glyphs.
    levels = [max(0, min(255, (value - 64) * 255 // 111)) for value in range(256)]
    image = ImageOps.invert(neutral.point(levels))
    raw = io.BytesIO()
    image.resize((image.width * scale, image.height * scale),
                 Image.Resampling.LANCZOS).save(raw, format="PNG")
    return raw.getvalue()


def member_anchors(words, name, ymin):
    """Do not confuse a member control with the group Selected statement."""
    for chunk in interaction.matching_spans(words, name):
        first = chunk[0]
        if first.y < ymin:
            continue
        preceding = [word.text for word in words if word.line == first.line and word.x < first.x]
        if "selected" not in interaction.normalize(" ".join(preceding)).split():
            yield first


def visible_member_rows(words, ymin):
    rows = {}
    for name in NAMES:
        candidates = list(member_anchors(words, name, ymin))
        if len(candidates) != 1:
            return None
        rows[name] = candidates[0].center[1]
    return rows if len(set(rows.values())) == len(NAMES) else None


def detail_readback(words, expanded):
    """Read Birch's own button and first fact; its neighbor can be above the fold."""
    anchors = list(member_anchors(words, NAMES[1], 48))
    if len(anchors) != 1:
        return None
    member = anchors[0]
    y = member.center[1]
    def spans(label):
        return [chunk[0] for chunk in interaction.matching_spans(words, label)]
    def same_row(label):
        return [word for word in spans(label)
                if word.x > member.x + member.w and abs(word.center[1] - y) <= 10]
    shown, opposite = ("Collapse", "Expand") if expanded else ("Expand", "Collapse")
    buttons = same_row(shown)
    if len(buttons) != 1 or same_row(opposite):
        return None
    # An unrelated Protocol elsewhere in the body is not evidence. The first
    # fact in this fixed dark fixture is directly below and left-aligned with
    # its member, before any next member's line; the value is Not observed.
    next_rows = [w.center[1] for w in member_anchors(words, NAMES[0], 48) if w.center[1] > y]
    until = min(next_rows, default=float("inf")) - 5
    labels = [word for word in spans("Protocol") if 12 < word.center[1] - y <= 62
              and word.center[1] < until and abs(word.x - member.x) <= 18]
    fact = {"member": NAMES[1], "member_y": y, "disclosure": shown,
            "disclosure_y": buttons[0].center[1]}
    if not expanded:
        return fact if not labels else None
    if len(labels) != 1:
        return None
    protocol = labels[0]
    values = [word for word in spans("Not observed") if 6 < word.center[1] - protocol.center[1] <= 34
              and word.center[1] < until and abs(word.x - protocol.x) <= 12]
    if len(values) != 1:
        return None
    return {**fact, "first_fact": "Protocol", "first_fact_y": protocol.center[1],
            "first_value": "Not observed", "first_value_y": values[0].center[1]}


def replay(viewport, desktop, audit_path):
    cell = {"viewport": viewport, "inputs": [], "checks": []}
    width, height = native.VIEWPORTS[viewport]
    field = {}

    def key(*keys):
        desktop.input("key", "--clearmodifiers", "--delay", "70", *keys)
        cell["inputs"].extend({"key": name} for name in keys)

    def type_text(text):
        desktop.type_chars(text)
        cell["inputs"].append({"synthetic_input": text})

    def check(step, observe):
        try:
            facts = observe() or {}
        except (interaction.NotObserved, ValueError) as error:
            cell["checks"].append({"step": step, "status": "not-observed", "detail": str(error),
                                   "frame_sha256": desktop.last_frame_sha256})
            return False
        cell["checks"].append({"step": step, "status": "observed", **facts,
                               "frame_sha256": desktop.last_frame_sha256})
        return True

    def frame_words(box, scale=3, prepare=rules_ocr.ocr_crop):
        with desktop.frame() as frame:
            if frame.size != (width, height):
                raise ValueError("captured client is not the requested viewport size")
            png = prepare(frame, box, scale)
        return interaction.read_words(desktop.recognize(png, "11", "tsv"), box[:2], scale)

    def route_readback():
        raw = navigation.dialog_readback(desktop)
        if raw is None:
            return False
        words, box, typed = raw
        return (interaction.normalize(typed) == "proxies"
                and navigation.result_point(words, box, ROUTE) is not None
                and navigation.result_point(words, box, "Go to Profiles") is None)

    def body_words():
        # Read the business body independently of the nav/command panel.
        left = (70 if width < 840 else 180)
        return frame_words((left, 48, width - 8, height - 6), prepare=dark_body_ocr)

    def pose(phase, first, extra=None):
        def observe():
            audit = read_audit(audit_path)
            if audit["rejected_intents"]:
                raise ValueError("the private host refused a non-scenario command")
            if not phase_observed(audit, phase):
                return None
            words = body_words()
            rows = visible_member_rows(words, field["box"][3])
            if rows is None or min(rows, key=rows.get) != first:
                return None
            if extra and not extra(words, rows):
                return None
            return {"row_y": rows, "first": first, "owner_phase": phase}
        return desktop.wait(observe, f"native phase {phase}: visible {first} before its neighbor")

    def initial():
        desktop.resize(viewport)
        key("ctrl+k")
        desktop.wait(lambda: navigation.dialog_readback(desktop), "actual local navigation panel")
        type_text("Proxies")
        desktop.wait(route_readback, "an exact Go to Proxies result below the actual typed input")
        key("Tab", "Return")

        def locate():
            # The actual NSH prompt can have low contrast. Restrict OCR to
            # the upper body and require its exact glyphs before any click.
            left = (70 if width < 840 else 180)
            words = frame_words((left, 45, width - 8, min(204, height - 8)), 4)
            matches = list(interaction.matching_spans(words, PROMPT))
            if len(matches) != 1:
                # Probe only prompt-height strips below the observed page
                # title. Contrast enhancement cannot substitute for the
                # entire literal prompt being recognized in its own strip.
                titles = list(interaction.matching_spans(words, "Proxies"))
                if len(titles) != 1:
                    return None
                title_y = titles[0][0].y
                strip_right = min(width - 8, left + 380)
                for delta in (16, 30, 44, 58):
                    top = title_y + delta
                    strip = frame_words((left, top, strip_right, top + 26), 4)
                    matches = list(interaction.matching_spans(strip, PROMPT))
                    if len(matches) == 1:
                        break
            if len(matches) != 1:
                return None
            chunk = matches[0]
            x, y = min(w.x for w in chunk), min(w.y for w in chunk)
            return (max(left, x - 5), y - 4, min(width - 8, x + 198),
                    max(w.y + w.h for w in chunk) + 5)

        field["box"] = desktop.wait(locate, "unique actual Proxies search input")
        cell["geometry"] = list((width, height))
        return {"search_box": field["box"], "ready": pose(0, NAMES[0])}

    def query():
        left, top, right, bottom = field["box"]
        point = ((left + right) // 2, (top + bottom) // 2)
        desktop.click(point)
        cell["inputs"].append({"click": "observed proxy search field", "xy": point})
        type_text("fixture")
        desktop.wait(lambda: navigation.read_query(desktop, field["box"], "fixture"),
                     "actual text ink in the Proxies input, not the member rows")
        return {"typed": "fixture"}

    def select():
        # This closed fixture has 5 sort, 3 preference, and 1 group stop,
        # then the 3 controls of Alder: the next Tab is Birch Select.
        # Enter is never scored on this count: the exact typed owner intent
        # and the visible owner-selected body must both come back.
        key(*(("Tab",) * 13), "Return")
        return pose(1, NAMES[0], lambda words, _: interaction.find_at(
            words, ("Selected Birch fixture",)))

    def pin():
        key("Tab", "Return")
        return pose(2, NAMES[1])

    def unpin():
        key("Return")
        return pose(3, NAMES[0])

    def details(expanded):
        key(*(("Tab", "Return") if expanded else ("Return",)))
        def observe():
            audit = read_audit(audit_path)
            if audit["rejected_intents"]:
                raise ValueError("the private host refused a non-scenario command")
            if not phase_observed(audit, 3):
                return None
            facts = detail_readback(body_words(), expanded)
            return {**facts, "owner_phase": 3} if facts else None
        label = "Collapse with the adjacent first fact and value" if expanded else "Expand without that fact"
        return desktop.wait(observe, f"the same Birch disclosure reads {label}")

    for step, fn in (
        ("keyboard-opens-real-proxies-with-ready-order", initial),
        ("actual-member-filter-typed", query),
        ("keyboard-selects-birch-and-reads-back", select),
        ("next-tab-pins-and-reorders-birch", pin),
        ("same-enter-unpins-and-restores-order", unpin),
        ("next-tab-opens-local-details", lambda: details(True)),
        ("same-enter-closes-local-details", lambda: details(False)),
    ):
        if not check(step, fn):
            break
    return cell


def passed(cells, viewports):
    if len(cells) != len(viewports) or {cell["viewport"] for cell in cells} != set(viewports):
        return False
    for cell in cells:
        checks = cell["checks"]
        actual = [check for check in checks if check["step"] != "exact-owner-ledger-no-other-intents"]
        if (tuple(cell.get("geometry", ())) != native.VIEWPORTS[cell["viewport"]]
                or len(checks) != len(NEEDED) or {c["step"] for c in checks} != NEEDED
                or any(c["status"] != "observed" for c in checks)
                or any(not HASH.fullmatch(c.get("frame_sha256") or "") for c in actual)
                or not phase_observed(cell.get("audit", {}), 3)):
            return False
    return True


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--fixture-binary", required=True, type=Path)
    parser.add_argument("--fixture-sha256", required=True)
    parser.add_argument("--mihomo", required=True, type=Path, help="locked staged asset; -v only")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--viewport", choices=("compact", "standard", "both"), default="compact")
    parser.add_argument("--observe-timeout", type=float, default=12)
    args = parser.parse_args(argv)
    if (not sys.platform.startswith("linux") or not 0 < args.observe_timeout <= 60
            or HASH.fullmatch(args.fixture_sha256) is None):
        parser.error("requires Linux, a bounded wait, and the exact example SHA-256")
    root, binary, kernel, out = (p.resolve() for p in (args.checkout, args.fixture_binary, args.mihomo, args.out))
    viewports = tuple(native.VIEWPORTS) if args.viewport == "both" else (args.viewport,)
    digest = native.product_build.digest
    channel_source = Path(__file__).with_name("native_x11_channel.c")
    try:
        interaction.require_physical_loopback()
        verify_fixture_bytes(args.fixture_binary, args.fixture_sha256, digest)
        source_hash = digest(root / SOURCE)
        asset = interaction.locked_asset(kernel, root)
        with tempfile.TemporaryDirectory(prefix="native-nsh-proxies-keyboard-") as directory:
            work = Path(directory)
            env = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, env, root)
            if not native.product_tree_clean(env, root):
                raise ValueError("fixture source checkout must be exact and clean")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=env["PATH"]):
                    raise ValueError(f"missing offline tool: {tool}")
            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env,
                           preexec_fn=seal, check=True, timeout=8)
            out.mkdir(parents=True, mode=0o700, exist_ok=False)
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(channel_source), "-o", str(channel)], env, timeout=30)
            staged = interaction.stage_product({"binary_path": binary,
                                                 "binary_sha256": args.fixture_sha256,
                                                 "working_directory": root},
                                                kernel, work / "bin", asset["sha256"])
            cells = []
            with native.private_xvfb(work, out, env) as (xenv, port):
                for viewport in viewports:
                    case = out / viewport
                    case.mkdir(mode=0o700)
                    cell = {"viewport": viewport, "inputs": [], "checks": []}
                    try:
                        with native.native_product_window("nsh-proxies-fixture", staged, work / viewport,
                                                          case, xenv, port, channel, seal) as app:
                            process, window, app_env, _ = app
                            desktop = interaction.Desktop(process, window, xenv, args.observe_timeout)
                            ledger = Path(app_env["MIHOMO_HOME"]) / AUDIT
                            cell = replay(viewport, desktop, ledger)
                        audit = read_audit(ledger)
                        cell["audit"] = audit
                        cell["checks"].append({"step": "exact-owner-ledger-no-other-intents",
                                               "status": "observed" if phase_observed(audit, 3) else "not-observed"})
                    except (OSError, ValueError, subprocess.SubprocessError, interaction.NotObserved) as error:
                        cell["checks"].append({"step": "fixture-window-or-audit", "status": "not-observed",
                                               "detail": str(error)})
                    cells.append(cell)
            if (native.checked_sha(args.sha, env, root) != tree or not native.product_tree_clean(env, root)
                    or digest(root / SOURCE) != source_hash or digest(binary) != args.fixture_sha256
                    or digest(staged["binary_path"]) != args.fixture_sha256):
                raise ValueError("source or executable changed during native verification")
        success = passed(cells, viewports)
        recipe = (Path(__file__), Path(interaction.__file__), Path(native.__file__),
                  Path(navigation.__file__), Path(rules_ocr.__file__), channel_source)
        receipt = {"kind": "test-only-native-nsh-proxies-keyboard", "real_linux_gtk_and_xtest": True,
                   "real_product_owner": False, "favorites_owner": "shared in-memory application",
                   "certifies_parity": False, "system_ime_verified": False,
                   "scope": "synthetic selection, in-memory favorite, and local details; no Core",
                   "fixture_commit": args.sha, "fixture_tree": tree, "fixture_source_sha256": source_hash,
                   "fixture_binary_sha256": args.fixture_sha256, "mihomo": asset,
                   "tool_sha256": {p.name: digest(p) for p in recipe}, "observations": cells, "success": success}
        output = out / "native-nsh-proxies-keyboard.json"
        output.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        print(f"{len(cells)} test-only native GTK cells: {output}")
        return 0 if success else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native NSH Proxies fixture refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
