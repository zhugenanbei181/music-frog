#!/usr/bin/env python3
"""Check source wiring, not pixels, of desktop scroll indicators.

NSH uses one built-in overlay theme. Slint's standard ScrollView owns its
native geometry; the app chooses axis and compact-mode visibility instead.
Run with --mode enforce, or --self-test for planted regression tests.
"""
from __future__ import annotations

import argparse
import re
from pathlib import Path

from rust_syntax import mask_noncode, mask_test_items

ROOT = Path(__file__).resolve().parents[2]
CONTRACT = Path("crates/infiltrator-contract/src/scrollbar.rs")
NSH = Path("crates/infiltrator-nsh/src")
SLINT = Path("crates/infiltrator-slint/ui")
METRICS = ("track_width_px", "thumb_radius_px", "min_thumb_length_px",
           "thumb_margin_px", "content_gutter_px", "fade_duration_ms",
           "idle_opacity", "active_opacity")
OFF = "ScrollBarPolicy.always-off"
COMPACT = "LumenTheme.compact-layout?ScrollBarPolicy.always-off:ScrollBarPolicy.as-needed"


def rust(text: str) -> str:
    return re.sub(r"\s+", "", mask_noncode(mask_test_items(text)))


def native_problems(contract: str, root: str, theme: str) -> list[str]:
    problems = []
    canonical = rust(contract)
    for field in METRICS:
        if f"{field}:Self::{field.upper()}" not in canonical:
            problems.append(f"shared default metrics lost {field}")
    if "IDLE_OPACITY:f32=0.0;" not in canonical:
        problems.append("the native hidden state requires transparent idle opacity")
    if "effect(scrollbars::install)" not in rust(root):
        problems.append("NSH App does not install its scroll theme")
    source = rust(theme)
    for field in METRICS:
        if field != "idle_opacity" and f"metrics.{field}" not in source:
            problems.append(f"NSH ignores shared {field}")
    for required in (
        "crate::SURFACE==SurfaceKind::NshDesktop",
        "set_scrollbar_theme(Some(desktop_theme(ScrollbarMetrics::DEFAULT)))",
        "bars.mode=ScrollbarMode::Hover", "bars.vertical=Some(", "bars.horizontal=Some(",
        "bars.motion.enter=f64::from(metrics.fade_duration_ms)",
        "bars.motion.exit=f64::from(metrics.fade_duration_ms)",
        "bars.min_thumb_length=px(metrics.min_thumb_length_px)",
        "StyleKey::Opacity", "StyleKey::BorderRadius",
    ):
        if required not in source:
            problems.append(f"NSH scrollbar missing {required}")
    return problems


def bodies(text: str):
    """Collect only the direct properties of each ScrollView, not its children."""
    code = mask_noncode(text)
    for entry in re.finditer(r"\bScrollView\s*\{", code):
        depth = 1
        body = []
        for char in code[entry.end():]:
            if char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if not depth:
                    break
            elif depth == 1:
                body.append(char)
        yield code.count("\n", 0, entry.start()) + 1, "".join(body)


def slint_problems(body: str) -> list[str]:
    problems = []
    visible = []
    for axis in ("vertical", "horizontal"):
        values = re.findall(rf"\b{axis}-scrollbar-policy\s*:\s*([^;]+);", body)
        if len(values) != 1:
            problems.append(f"expected one {axis} policy")
            continue
        value = re.sub(r"\s+", "", values[0])
        if value == COMPACT:
            visible.append(axis)
        elif value != OFF:
            problems.append(f"the {axis} rail must be compact-hidden and otherwise as-needed")
    if len(visible) > 1:
        problems.append("a Slint viewport may not expose both rails")
    return problems


def check(root: Path = ROOT) -> list[str]:
    def read(path: Path) -> str:
        return (root / path).read_text(encoding="utf-8")

    theme = NSH / "scrollbars.rs"
    problems = native_problems(read(CONTRACT), read(NSH / "lib.rs"), read(theme))
    for path in sorted((root / NSH).rglob("*.rs")):
        if path == root / theme:
            continue
        if re.search(r"\.scrollbar\(|\bset_scrollbar_theme\(", rust(read(path))):
            problems.append(f"{path.relative_to(root)} bypasses the NSH theme")
    views = 0
    for path in sorted((root / SLINT).rglob("*.slint")):
        for line, body in bodies(read(path)):
            views += 1
            problems.extend(f"{path.relative_to(root)}:{line}: {reason}"
                            for reason in slint_problems(body))
    if not views:
        problems.append("no Slint ScrollView was examined")
    return problems


def self_test() -> None:
    def read(path: Path) -> str:
        return (ROOT / path).read_text(encoding="utf-8")

    contract, app, bars = read(CONTRACT), read(NSH / "lib.rs"), read(NSH / "scrollbars.rs")
    assert not native_problems(contract, app, bars)
    assert native_problems(contract, app, bars.replace("ScrollbarMode::Hover", "ScrollbarMode::Always"))
    assert native_problems(contract, app, bars.replace("metrics.track_width_px", "6.0"))
    assert native_problems(contract, app.replace("effect(scrollbars::install)", ""), bars)
    policy = f"vertical-scrollbar-policy: {COMPACT}; horizontal-scrollbar-policy: {OFF};"
    assert not slint_problems(policy)
    assert slint_problems(policy.replace(COMPACT, "ScrollBarPolicy.always-on"))
    assert slint_problems(policy.replace(f": {OFF};", f": {COMPACT};"))
    nested = list(bodies("ScrollView { ScrollView { " + policy + " } }"))
    assert len(nested) == 2 and slint_problems(nested[0][1]) and not slint_problems(nested[1][1])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("report", "enforce"), default="report")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    try:
        violations = check()
        if args.self_test:
            self_test()
    except OSError as error:
        print(f"scrollbar contract guard: {error}")
        return 1
    for issue in violations:
        print(f"VIOLATION [{args.mode}]: {issue}")
    print(f"scrollbar contract guard: source checks only, violations={len(violations)}")
    return int(bool(violations) and (args.self_test or args.mode == "enforce"))


if __name__ == "__main__":
    raise SystemExit(main())
