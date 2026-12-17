#!/usr/bin/env python3
"""Private synthetic GTK check for Connections search text and keyboard focus paint."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def take(desktop):
    with desktop.frame() as frame:
        return frame.convert("RGB"), desktop.last_frame_sha256


def text_bounds(probe, desktop, image, box, expected):
    png = probe.rules.ocr_crop(image, box, 3)
    # Sparse OCR skips outlined controls; block OCR can still read their
    # interior. Use exact line text, not a guess about how many OCR words
    # carry a host and port separated by punctuation.
    wanted = probe.interaction.normalize(expected)
    for mode in ("11", "6"):
        words = probe.interaction.read_words(desktop.recognize(png, mode, "tsv"), box[:2], 3)
        lines = [line for line in probe.rules.line_words(words)
                 if probe.interaction.normalize(" ".join(w.text for w in line)) == wanted]
        if len(lines) == 1:
            return probe.line_box(lines[0])
    return None


def color_witness(pixels, image, box):
    x0, y0, x1, y1 = box
    sample = image.crop((x0 - 3, y0 - 3, x1 + 3, y1 + 3))
    counts = Counter(sample.get_flattened_data())
    bg, total = counts.most_common(1)[0]
    if total <= sample.width * sample.height // 2:
        raise pixels.Unproven("no uniform background behind the actual input glyphs")
    ink_choices = [((pixels.contrast(color, bg)), count, color) for color, count in counts.items()
                   if color != bg and count >= max(12, sample.width // 16)]
    if not ink_choices:
        raise pixels.Unproven("no repeated native ink in the OCR glyph crop")
    ratio, count, ink = max(ink_choices)
    return {"text_box": box, "background_rgb": bg, "ink_rgb": ink,
            "sampled_ink_pixels": count, "contrast_ratio": round(ratio, 3)}


def rim_witness(pixels, baseline, focused, text_box, background):
    x0, y0, x1, y1 = text_box
    left, right = x1 + 15, min(baseline.width - 28, x1 + 255)
    if right - left < 150 or focused.size != baseline.size:
        raise pixels.Unproven("cannot isolate a long non-text section of the search field")
    old, new = baseline.load(), focused.load()
    mid = (y0 + y1) // 2
    def field_row(y):
        return sum(old[x, y] == background for x in range(left, right)) / (right - left) >= 0.8
    if not field_row(mid):
        raise pixels.Unproven("the region beside the input text is not its background")
    top = bottom = mid
    while top > mid - 40 and field_row(top - 1):
        top -= 1
    while bottom < mid + 40 and field_row(bottom + 1):
        bottom += 1
    if not 15 <= bottom - top <= 58:
        raise pixels.Unproven("the measured focus edges are not the search field")
    def edge(ys):
        def row(y):
            ink = [new[x, y] for x in range(left, right) if old[x, y] != new[x, y]
                   and pixels.contrast(new[x, y], background) >= 3]
            return (len(ink), y, Counter(ink).most_common(1)[0][0] if ink else None)
        count, y, color = max(row(y) for y in ys)
        if count / (right - left) < 0.7:
            raise pixels.Unproven("keyboard navigation did not add a long contrasting edge on the input")
        return {"y": y, "pixels": count, "ink_rgb": color,
                "contrast_ratio": round(pixels.contrast(color, background), 3)}
    return {"x_range": [left, right], "field_fill_edges": [top, bottom],
            "top_rim": edge(range(top - 5, top + 3)), "bottom_rim": edge(range(bottom - 2, bottom + 6))}


def replay(probe, desktop, viewport):
    NAV = probe.navigation
    LABEL = "Search connections"
    QUERY = "west.fixture.test:8443"
    size = probe.native.VIEWPORTS[viewport]
    desktop.resize(viewport)
    desktop.visible(NAV.OVERVIEW_MARKERS, (NAV.TITLE,))
    desktop.input("key", "--clearmodifiers", "ctrl+k")
    desktop.wait(lambda: NAV.dialog_readback(desktop), "real navigation pane")
    desktop.type_chars(probe.DESTINATION)
    target = desktop.wait(lambda: NAV.filtered_result(NAV.dialog_readback(desktop), probe.DESTINATION),
                          "unique Connections destination")
    desktop.click(target)
    desktop.visible(("Active connections", "Total upload"), (NAV.TITLE,))

    def before():
        image, digest = take(desktop)
        if image.size != size:
            return None
        region = (180 if size[0] >= 840 else 67, 100, size[0] - 8, min(396, size[1]))
        hint = text_bounds(probe, desktop, image, region, probe.PROMPT)
        if hint is not None and hint[1] > region[1]:
            # The placeholder starts with the same two words. Only the
            # separate painted line above it qualifies as the label.
            above = (region[0], region[1], region[2], hint[1] - 1)
            label = text_bounds(probe, desktop, image, above, LABEL)
            if label is not None and label[3] < hint[1]:
                return image, digest, label, hint
        return None

    baseline, shot, label, field = desktop.wait(before, "distinct explicit label above the real search placeholder")
    placeholder = color_witness(probe.pixels, baseline, field)
    if placeholder["contrast_ratio"] < 4.5:
        raise probe.pixels.Unproven(f"low actual placeholder contrast: {placeholder}")
    desktop.click(((field[0] + field[2]) // 2, (field[1] + field[3]) // 2))
    desktop.input("key", "--clearmodifiers", "--delay", "110", "Tab", "shift+Tab")
    reason = None
    def focus():
        nonlocal reason
        image, digest = take(desktop)
        try:
            return rim_witness(probe.pixels, baseline, image, field, placeholder["background_rgb"]), digest
        except probe.pixels.Unproven as error:
            reason = str(error)
            return None
    try:
        rim, focus_hash = desktop.wait(focus, "native focus rim on the original Connections field after Tab/Shift+Tab")
    except probe.interaction.NotObserved as error:
        raise probe.interaction.NotObserved(f"{error} ({reason})") from error
    # No more click: the keyboard return to the field must make typing work.
    desktop.type_chars(QUERY)
    desktop.visible(("Showing 1 of 3 connections",))
    def typed():
        image, digest = take(desktop)
        region = (field[0] - 4, field[1] - 6, min(field[2] + 6, size[0] - 12), field[3] + 6)
        box = text_bounds(probe, desktop, image, region, QUERY)
        if box is None:
            return None
        paint = color_witness(probe.pixels, image, box)
        if paint["contrast_ratio"] < 4.5:
            raise probe.pixels.Unproven(f"low actual typed contrast: {paint}")
        return paint, digest
    typed_ink, typed_hash = desktop.wait(typed, "actual typed synthetic query in the same field")
    return {"viewport": viewport, "geometry": size, "label": LABEL, "label_box": label,
            "placeholder": {**placeholder, "frame_sha256": shot},
            "focus_after_tab_and_shift_tab": {**rim, "frame_sha256": focus_hash},
            "typed_without_refocus": {**typed_ink, "frame_sha256": typed_hash}, "count": [1, 3]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("helpers", "checkout", "fixture", "mihomo", "out"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--fixture-sha256", required=True)
    a = parser.parse_args()
    helper, root, binary, kernel, out = (p.resolve() for p in (a.helpers, a.checkout, a.fixture, a.mihomo, a.out))
    sys.path.insert(0, str(helper))
    import native_nsh_connections_highlight_smoke as probe
    native = probe.native
    digest = native.product_build.digest
    recipe = Path(__file__).resolve()
    recipe_files = [recipe, helper / "native_x11_channel.c", *(Path(m.__file__) for m in
                    (probe, native, probe.interaction, probe.navigation, probe.rules, probe.pixels))]
    tool_hashes = {p.name: digest(p) for p in recipe_files}
    if not sys.platform.startswith("linux") or not re.fullmatch(r"[0-9a-f]{64}", a.fixture_sha256):
        parser.error("requires Linux and the full SHA256 of the fixed fixture")
    probe.interaction.require_physical_loopback()
    if binary.name != probe.EXAMPLE or digest(binary) != a.fixture_sha256:
        raise ValueError("use the exact fixed Connections fixture ELF")
    asset = probe.interaction.locked_asset(kernel, root)
    source = digest(root / probe.SOURCE)
    with tempfile.TemporaryDirectory(prefix="native-nsh-connections-search-paint-") as tmp:
        work = Path(tmp)
        env = native.runtime_environment(work / "driver")
        tree = native.checked_sha(a.sha, env, root)
        if not native.product_tree_clean(env, root):
            raise ValueError("the fixed example checkout must be clean")
        seal = native.load_seal()
        subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=env,
                       preexec_fn=seal, check=True, timeout=8)
        channel = work / "native_x11_channel.so"
        native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                    str(helper / "native_x11_channel.c"), "-o", str(channel)], env, timeout=30)
        product = probe.interaction.stage_product(
            {"binary_path": binary, "binary_sha256": a.fixture_sha256, "working_directory": root},
            kernel, work / "bin", asset["sha256"],
        )
        out.mkdir(mode=0o700, exist_ok=False)
        cells = []
        with native.private_xvfb(work, out, env) as (xenv, port):
            for viewport in native.VIEWPORTS:
                folder = out / viewport
                folder.mkdir(mode=0o700)
                case = {"viewport": viewport}
                try:
                    with native.native_product_window("nsh-connections-search", product, work / viewport,
                                                      folder, xenv, port, channel, seal) as app:
                        process, window, app_env, _ = app
                        desktop = probe.interaction.Desktop(process, window, xenv, 12)
                        try:
                            case.update(replay(probe, desktop, viewport))
                            case["status"] = "observed"
                        except (probe.interaction.NotObserved, probe.pixels.Unproven) as error:
                            case.update(status="not-observed", detail=str(error), frame_sha256=desktop.last_frame_sha256)
                    audit = probe.audit_metrics(Path(app_env["MIHOMO_HOME"]) / probe.AUDIT)
                    case["synthetic_owner_audit"] = audit
                    if audit["snapshot_reads"] < 1 or audit["write_attempts_rejected"] != 0:
                        case.update(status="not-observed", detail="owner read or zero writes not established")
                except (OSError, ValueError, subprocess.SubprocessError) as error:
                    case.update(status="not-observed", detail=str(error))
                cells.append(case)
        if (native.checked_sha(a.sha, env, root) != tree or not native.product_tree_clean(env, root)
                or digest(root / probe.SOURCE) != source or digest(binary) != a.fixture_sha256
                or digest(product["binary_path"]) != a.fixture_sha256
                or {p.name: digest(p) for p in recipe_files} != tool_hashes):
            raise ValueError("source, binary and tools must stay pinned throughout the check")
    success = len(cells) == 2 and all(c.get("status") == "observed" for c in cells)
    receipt = out / "native-connections-search-paint.json"
    receipt.write_text(json.dumps({"kind": "test-only-native-nsh-connections-search-readability",
        "fixture_commit": a.sha, "fixture_tree": tree, "fixture_binary_sha256": a.fixture_sha256,
        "fixture_source_sha256": source, "tool_sha256": tool_hashes, "mihomo": asset,
        "scope": "dark GTK paint on fixed synthetic owner; no real connection or system IME",
        "certifies_parity": False, "observations": cells, "success": success}, indent=2) + "\n")
    print(receipt)
    return 0 if success else 1


if __name__ == "__main__":
    raise SystemExit(main())
