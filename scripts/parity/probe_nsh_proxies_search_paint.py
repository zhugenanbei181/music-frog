#!/usr/bin/env python3
"""Pinned synthetic GTK Proxies search: actual ink, keyboard focus, and local filtering."""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import native_nsh_connections_highlight_smoke as painted
import native_nsh_proxies_keyboard_smoke as seed
from probe_nsh_connections_search_paint import color_witness, rim_witness, text_bounds


native, interaction, navigation = seed.native, seed.interaction, seed.navigation
QUERY = "Birch fixture"
STEP_NAMES = ("unfocused-placeholder-ink", "keyboard-focus-rim", "typed-ink-and-local-filter")


def capture(desktop, size):
    with desktop.frame() as frame:
        if frame.size != size:
            raise ValueError(f"expected native {size}, got {frame.size}")
        raw = frame.fp.getvalue()
        image = frame.convert("RGB")
    return image, raw


def record_frame(case_dir, name, raw, facts):
    (case_dir / f"{name}.png").write_bytes(raw)
    return {"step": name, **facts, "frame_sha256": hashlib.sha256(raw).hexdigest()}


def row_visible(words, name):
    # The selected member is also named in a passive group status line.
    # Require the real member row and its neighboring disclosure or favorite.
    controls = [span[0].center[1] for action in ("Expand", "Favorite")
                for span in interaction.matching_spans(words, action)]
    rows = [span[0].center[1] for span in interaction.matching_spans(words, name)
            if any(abs(span[0].center[1] - y) <= 9 for y in controls)]
    return len(rows) == 1


def replay(desktop, viewport, case_dir, audit_path, case):
    size = native.VIEWPORTS[viewport]
    width, height = size
    left = 70 if width < 840 else 180
    case["checks"], case["inputs"] = [], []
    step = "open-actual-proxies-from-local-preview"

    def key(*keys):
        desktop.input("key", "--clearmodifiers", "--delay", "110", *keys)
        case["inputs"].extend({"key": key} for key in keys)

    def type_text(value):
        desktop.type_chars(value)
        case["inputs"].append({"synthetic_input": value})

    def words(image):
        box = (left, 158, width - 8, height - 4)
        return interaction.read_words(desktop.recognize(seed.dark_body_ocr(image, box, 3), "11", "tsv"),
                                      box[:2], 3)

    def exact_result():
        read = navigation.dialog_readback(desktop)
        if read is None:
            return False
        parsed, field, typed = read
        return (interaction.normalize(typed) == "proxies"
                and navigation.result_point(parsed, field, seed.ROUTE) is not None
                and navigation.result_point(parsed, field, "Go to Profiles") is None)

    def observation():
        if not seed.phase_observed(seed.read_audit(audit_path), 0):
            return None
        image, raw = capture(desktop, size)
        region = (left, 101, min(left + 380, width - 12), 160)
        box = text_bounds(painted, desktop, image, region, seed.PROMPT)
        if box is not None:
            return image, raw, box
        return None

    try:
        desktop.resize(viewport)
        case["geometry"] = size
        key("ctrl+k")
        desktop.wait(lambda: navigation.dialog_readback(desktop), "actual navigation dialog")
        type_text("Proxies")
        desktop.wait(exact_result, "typed local Proxies result, not the search field")
        key("Tab", "Return")

        step = STEP_NAMES[0]
        baseline, raw, hint = desktop.wait(observation, "painted Proxies prompt after opening local route")
        paint = color_witness(painted.pixels, baseline, hint)
        case["checks"].append(record_frame(case_dir, step, raw, paint))
        if paint["contrast_ratio"] < 4.5:
            raise ValueError("native prompt contrast below 4.5:1")

        step = STEP_NAMES[1]
        x, y = (hint[0] + hint[2]) // 2, (hint[1] + hint[3]) // 2
        desktop.click((x, y))
        case["inputs"].append({"click": "actual painted Proxies field", "xy": [x, y]})
        key("Tab", "shift+Tab")
        rim_error = None

        def focused():
            nonlocal rim_error
            image, raw = capture(desktop, size)
            try:
                rim = rim_witness(painted.pixels, baseline, image, hint, paint["background_rgb"])
                return raw, rim
            except painted.pixels.Unproven as error:
                rim_error = str(error)
                return None

        try:
            raw, rim = desktop.wait(focused, "two newly painted edges after Tab / Shift+Tab")
        except interaction.NotObserved as error:
            raise interaction.NotObserved(f"{error} ({rim_error})") from error
        case["checks"].append(record_frame(case_dir, step, raw, rim))

        step = STEP_NAMES[2]
        # Establish Alder in the actual baseline scroll viewport before
        # requiring it to disappear. The group's remaining "Selected: Alder"
        # text is not a member row and does not compromise filtering.
        if not all(row_visible(words(baseline), name) for name in seed.NAMES):
            raise interaction.NotObserved("initial Alder and Birch rows were not both independently visible")
        type_text(QUERY)
        # Return focus has already been proved. Leave the field by keyboard
        # only to keep its caret out of the raw glyph measurement.
        key("Tab")

        def typed():
            image, raw = capture(desktop, size)
            region = (hint[0] - 5, hint[1] - 5, hint[2] + 8, hint[3] + 5)
            ink = text_bounds(painted, desktop, image, region, QUERY)
            if ink is None:
                return None
            body_words = words(image)
            if not row_visible(body_words, QUERY) or row_visible(body_words, "Alder fixture"):
                return None
            return raw, color_witness(painted.pixels, image, ink)

        raw, typed_ink = desktop.wait(typed, "exact typed query inside the original field, only Birch of the two rows")
        case["checks"].append(record_frame(case_dir, step, raw, typed_ink))
        if typed_ink["contrast_ratio"] < 4.5:
            raise ValueError("native typed ink contrast below 4.5:1")
        case["status"] = "observed"
    except (interaction.NotObserved, painted.pixels.Unproven, ValueError) as error:
        case.update(status="not-observed", first_not_observed=step, detail=str(error),
                    frame_sha256=desktop.last_frame_sha256)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--fixture-binary", required=True, type=Path)
    parser.add_argument("--fixture-sha256", required=True)
    parser.add_argument("--mihomo", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--viewport", choices=("standard", "compact", "both"), default="compact")
    args = parser.parse_args()
    if not sys.platform.startswith("linux"):
        parser.error("actual Linux GTK and the native socket seal are required")
    root, binary, kernel, out = (p.resolve() for p in (args.checkout, args.fixture_binary, args.mihomo, args.out))
    digest = native.product_build.digest
    channel_source = Path(seed.__file__).with_name("native_x11_channel.c")
    modules = (seed, native, painted, painted.rules, painted.pixels, interaction, navigation, native.product_build)
    tools = [Path(__file__), channel_source, channel_source.with_name("probe_nsh_connections_search_paint.py"),
             *(Path(m.__file__) for m in modules)]
    tool_hashes = {path.name: digest(path) for path in tools}
    cells = []
    try:
        interaction.require_physical_loopback()
        seed.verify_fixture_bytes(args.fixture_binary, args.fixture_sha256, digest)
        fixture_source = digest(root / seed.SOURCE)
        asset = interaction.locked_asset(kernel, root)
        with tempfile.TemporaryDirectory(prefix="native-nsh-proxies-search-paint-") as tmp:
            work = Path(tmp)
            env = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, env, root)
            if not native.product_tree_clean(env, root):
                raise ValueError("only the exact clean local verification tree may run")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=env["PATH"]):
                    raise ValueError(f"missing offline tool: {tool}")
            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env, preexec_fn=seal,
                           check=True, timeout=8)
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(channel_source), "-o", str(channel)], env, timeout=30)
            staged = interaction.stage_product(
                {"binary_path": binary, "binary_sha256": args.fixture_sha256, "working_directory": root},
                kernel, work / "bin", asset["sha256"],
            )
            out.mkdir(parents=True, mode=0o700, exist_ok=False)
            with native.private_xvfb(work, out, env) as (xenv, port):
                for viewport in tuple(native.VIEWPORTS) if args.viewport == "both" else (args.viewport,):
                    case_dir = out / viewport
                    case_dir.mkdir(mode=0o700)
                    case = {"viewport": viewport}
                    try:
                        with native.native_product_window("nsh-proxies-search-paint", staged, work / viewport,
                                                          case_dir, xenv, port, channel, seal) as app:
                            process, window, app_env, _ = app
                            desktop = interaction.Desktop(process, window, xenv, 12)
                            ledger = Path(app_env["MIHOMO_HOME"]) / seed.AUDIT
                            replay(desktop, viewport, case_dir, ledger, case)
                        case["audit"] = seed.read_audit(ledger)
                        if not seed.phase_observed(case["audit"], 0):
                            case.update(status="not-observed", detail="native owner read or zero writes unproven",
                                        first_not_observed=case.get("first_not_observed", "owner-audit"))
                    except (OSError, ValueError, subprocess.SubprocessError, interaction.NotObserved) as error:
                        case.update(status="not-observed", detail=str(error),
                                    first_not_observed=case.get("first_not_observed", "sealed-window-or-audit"))
                    cells.append(case)
            if (native.checked_sha(args.sha, env, root) != tree or not native.product_tree_clean(env, root)
                    or digest(root / seed.SOURCE) != fixture_source or digest(binary) != args.fixture_sha256
                    or digest(staged["binary_path"]) != args.fixture_sha256
                    or {path.name: digest(path) for path in tools} != tool_hashes):
                raise ValueError("build identity, fixture source, stale copy, or driver changed during replay")
        success = all(case.get("status") == "observed" for case in cells)
        report = {"kind": "test-only-native-nsh-proxies-search-paint", "actual_native_gtk": True,
                  "product_owner": False, "certifies_parity": False, "system_ime_verified": False,
                  "fixture_commit": args.sha, "fixture_tree": tree, "fixture_binary_sha256": args.fixture_sha256,
                  "fixture_source_sha256": fixture_source, "tool_sha256": tool_hashes, "mihomo": asset,
                  "scope": "dark Linux GTK paint in the isolated synthetic Proxies view",
                  "observations": cells, "success": success}
        receipt = out / "native-nsh-proxies-search-paint.json"
        receipt.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(f"{len(cells)} actual GTK paint cells: {receipt}")
        return 0 if success else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native Proxies paint refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
