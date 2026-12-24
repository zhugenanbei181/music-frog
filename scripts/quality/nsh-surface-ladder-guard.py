#!/usr/bin/env python3
"""NSH-021: one surface ladder per skin, and a state that never answers itself.

The NSH shell paints its page, its navigation rail and its cards from the
shared contract palette, not from a private set of greys:
`components/ui.rs` reads `nsh_base::theme()` and
`infiltrator_contract::design_tokens::skin_core(skin)`, and `shell.rs` hands
those tokens to the NSH theme vocabulary. The one owner of a skin's surface
colours is `crates/infiltrator-contract/src/design_tokens.rs`; this guard reads
its numbers instead of carrying a second copy of any hex value.

The measured failure this rule comes from is the Slint one (SLINT-007, then
SLINT-009 on the same ladder): a skin whose card sat *below* its own page, and
hover / pressed expressions that resolved to the tier they sat on, so the state
answered nothing. The same shape is possible here, one skin at a time, and a
palette is exactly the kind of number nobody re-measures by eye.

The rules this guard holds:

1. **the ladder climbs, in the skin's own polarity** - for every skin in
   `skin_core`, canvas -> sidebar -> card is strictly monotonic in luminance.
   The direction is the palette's own: a skin whose card is brighter than its
   canvas must climb all the way (dark skins do - elevation is light), and a
   skin whose card is darker must fall all the way. Forest is the live
   exception recorded in `ACCEPTED_LADDER`: its rail is a saturated green
   below the pale page, so the rail is a recess, not an elevation, and the
   ladder owner has to decide which it is.
2. **no rung is a no-op** - `control_bg` composited over the card differs from
   the card by more than the shared judge's ground tolerance
   (`GROUND_DELTA`, the summed 8-bit channel distance under which two fills
   read as one ground in `scripts/parity/space_utilization.py`).
3. **a state never reads as its container** - `hover` over the card and
   `pressed` over the card each differ from the card, and `pressed` differs
   from `hover`; a wash that resolves to the surface under it is the dead
   state the Slint guard already measured.
4. **one palette** - `components/ui.rs` declares no colour literal (it reads
   `theme()` / the contract tokens), and no NSH page or component module
   hardcodes a colour the ladder owns. The live exceptions are the modal
   scrims recorded in `ACCEPTED_LADDER`: a private black veil where the
   interaction palette already publishes `scrim` per skin.

`ACCEPTED_LADDER` is a ratchet, not an exemption list: an entry may only
shrink, a stale entry is reported for deletion, and any new finding fails.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from rust_syntax import mask_test_items  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
TOKENS = ROOT / "crates/infiltrator-contract/src/design_tokens.rs"
NSH = ROOT / "crates/infiltrator-nsh/src"
UI = NSH / "components/ui.rs"

# The shared judge's ground tolerance: the summed 8-bit channel distance under
# which two fills read as the same ground (scripts/parity/space_utilization.py).
GROUND_DELTA = 18
# A ladder step smaller than this is flat to the eye (about half an 8-bit step).
MIN_STEP = 0.002

# One arm of `skin_core` / `skin_interaction`, by skin.
ARM = re.compile(r"ThemeSkin::(\w+)\s*=>\s*(\w+)\s*\{")
CORE_FIELD = re.compile(
    r"\b(canvas|sidebar|card|control_bg)\s*:\s*RgbaToken::(rgb|rgba)\(([^)]*)\)"
)
INTERACTION_FIELD = re.compile(
    r"\b(hover|pressed|scrim)\s*:\s*RgbaToken::(rgb|rgba)\(([^)]*)\)"
)
# A colour written by hand: a constructor with numeric channels, a hex
# string, or an `Rgba { .. }` block of numbers. A token converted field by
# field (`Rgba { r: value.r, ... }`) is not a literal, and neither is a fully
# transparent marker (`a: 0.0`), which paints nothing.
COLOUR_CALL = re.compile(r"\bColor::(?:rgb|rgba)\s*\([^)]*\)")
HEX_LITERAL = re.compile(r"\"#[0-9a-fA-F]{3,8}\"")
RGBA_BLOCK = re.compile(r"\bRgba\s*\{\s*r:\s*[0-9][^}]*\}")

# The live exceptions, keyed by (rule, subject) with how many times each
# occurs and one line on why. A ratchet: it may only shrink, and a stale entry
# is reported so it cannot outlive its finding.
ACCEPTED_LADDER: dict[tuple[str, str], tuple[int, str]] = {
    ("ladder", "Forest"): (
        1,
        "the forest rail (0.851, 0.910, 0.843) is darker than its page "
        "(0.945, 0.965, 0.937) while the card is white: the rail is a recess, "
        "not an elevation. The ladder owner must decide which it is; the guard "
        "keeps the question visible instead of letting the palette drift",
    ),
}

Finding = tuple[str, str, str]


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


def function_arms(text: str, signature: str) -> dict[str, str]:
    """The `match skin` arm bodies of one function, by skin name."""
    match = re.search(signature, text)
    if match is None:
        return {}
    brace = text.find("{", match.end())
    if brace < 0:
        return {}
    end = match_brace(text, brace)
    body = text[brace : end + 1] if end > 0 else ""
    arms: dict[str, str] = {}
    for arm in ARM.finditer(body):
        opening = arm.end() - 1
        closing = match_brace(body, opening)
        if closing < 0:
            continue
        arms[arm.group(1)] = body[opening + 1 : closing]
    return arms


def channels(match: re.Match[str]) -> tuple[float, float, float, float]:
    """One `RgbaToken::rgb/rgba(..)` match as (r, g, b, a)."""
    values = [float(value) for value in match.group(3).split(",")]
    while len(values) < 4:
        values.append(1.0)
    return values[0], values[1], values[2], values[3]


def core_palette(tokens: str) -> dict[str, dict[str, tuple[float, float, float, float]]]:
    """Every skin's core surface tokens, read from the owner's source."""
    palettes: dict[str, dict[str, tuple[float, float, float, float]]] = {}
    for skin, body in function_arms(
        tokens, r"pub\s+const\s+fn\s+skin_core\s*\("
    ).items():
        fields = {
            match.group(1): channels(match) for match in CORE_FIELD.finditer(body)
        }
        palettes[skin] = fields
    return palettes


def interaction_palette(
    tokens: str,
) -> dict[str, dict[str, tuple[float, float, float, float]]]:
    """Every skin's interaction washes, read from the owner's source."""
    palettes: dict[str, dict[str, tuple[float, float, float, float]]] = {}
    for skin, body in function_arms(
        tokens, r"pub\s+const\s+fn\s+skin_interaction\s*\("
    ).items():
        palettes[skin] = {
            match.group(1): channels(match)
            for match in INTERACTION_FIELD.finditer(body)
        }
    return palettes


def luminance(token: tuple[float, float, float, float]) -> float:
    """The perceived brightness of a colour, its alpha ignored."""
    r, g, b, _a = token
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def channel_distance(
    first: tuple[float, float, float, float],
    second: tuple[float, float, float, float],
) -> float:
    """The summed 8-bit channel distance the shared judge compares grounds by."""
    return sum(abs(first[index] - second[index]) for index in range(3)) * 255.0


def composite(
    over: tuple[float, float, float, float],
    under: tuple[float, float, float, float],
) -> tuple[float, float, float, float]:
    """`over` painted on the opaque `under`."""
    alpha = over[3]
    return (
        over[0] * alpha + under[0] * (1.0 - alpha),
        over[1] * alpha + under[1] * (1.0 - alpha),
        over[2] * alpha + under[2] * (1.0 - alpha),
        1.0,
    )


def ladder_findings(
    palettes: dict[str, dict[str, tuple[float, float, float, float]]],
) -> list[Finding]:
    """Canvas -> sidebar -> card climbs, in the direction the skin declares."""
    found: list[Finding] = []
    for skin, fields in sorted(palettes.items()):
        missing = {"canvas", "sidebar", "card"} - set(fields)
        if missing:
            found.append(
                (
                    "ladder",
                    skin,
                    f"the {skin} palette declares no {', '.join(sorted(missing))}; "
                    "the three surface rungs are the ladder",
                )
            )
            continue
        canvas, sidebar, card = fields["canvas"], fields["sidebar"], fields["card"]
        polarity = 1.0 if luminance(card) > luminance(canvas) else -1.0
        direction = "climb" if polarity > 0 else "fall"
        for lower, upper, label in (
            (canvas, sidebar, "canvas -> sidebar"),
            (sidebar, card, "sidebar -> card"),
        ):
            step = (luminance(upper) - luminance(lower)) * polarity
            if step <= MIN_STEP:
                found.append(
                    (
                        "ladder",
                        skin,
                        f"the {skin} ladder does not run monotonically ({direction}) "
                        f"at {label}: {luminance(lower):.4f} -> "
                        f"{luminance(upper):.4f} (polarity {polarity:+.0f}); a rung "
                        "that reverses is not an elevation",
                    )
                )
    return found


def control_findings(
    palettes: dict[str, dict[str, tuple[float, float, float, float]]],
) -> list[Finding]:
    """A control fill on a card is a different ground, not the card again."""
    found: list[Finding] = []
    for skin, fields in sorted(palettes.items()):
        if "card" not in fields or "control_bg" not in fields:
            found.append(
                (
                    "control",
                    skin,
                    f"the {skin} palette declares no card/control_bg pair; "
                    "a control on a card has no owner",
                )
            )
            continue
        card = fields["card"]
        control = composite(fields["control_bg"], card)
        delta = channel_distance(control, card)
        if delta <= GROUND_DELTA:
            found.append(
                (
                    "control",
                    skin,
                    f"the {skin} control fill reads as the card it sits on "
                    f"(channel distance {delta:.0f} <= {GROUND_DELTA}); a recessed "
                    "control must be a different ground",
                )
            )
    return found


def state_findings(
    cores: dict[str, dict[str, tuple[float, float, float, float]]],
    interactions: dict[str, dict[str, tuple[float, float, float, float]]],
) -> list[Finding]:
    """Hover and pressed never resolve to the surface they sit on."""
    found: list[Finding] = []
    for skin, states in sorted(interactions.items()):
        card = cores.get(skin, {}).get("card")
        if card is None:
            continue
        for name in ("hover", "pressed"):
            if name not in states:
                found.append(
                    ("state", skin, f"the {skin} interaction palette declares no {name}")
                )
                continue
            wash = composite(states[name], card)
            delta = channel_distance(wash, card)
            if delta <= GROUND_DELTA:
                found.append(
                    (
                        "state",
                        skin,
                        f"the {skin} {name} wash reads as the card under it "
                        f"(channel distance {delta:.0f} <= {GROUND_DELTA}); the "
                        "state is a no-op",
                    )
                )
        if "hover" in states and "pressed" in states:
            delta = channel_distance(
                composite(states["pressed"], card), composite(states["hover"], card)
            )
            if delta <= GROUND_DELTA:
                found.append(
                    (
                        "state",
                        skin,
                        f"the {skin} pressed wash reads as its hover "
                        f"(channel distance {delta:.0f} <= {GROUND_DELTA}); "
                        "pressed must answer more than hover",
                    )
                )
    return found


def colour_literals(text: str) -> list[re.Match[str]]:
    """Every hand-written colour in one module, transparent markers excluded."""
    found = list(COLOUR_CALL.finditer(text)) + list(HEX_LITERAL.finditer(text))
    for block in RGBA_BLOCK.finditer(text):
        alpha = re.search(r"\ba\s*:\s*([0-9.]+)", block.group(0))
        if alpha is not None and float(alpha.group(1)) == 0.0:
            continue
        found.append(block)
    return sorted(found, key=lambda match: match.start())


def literal_findings(modules: dict[pathlib.Path, str]) -> list[Finding]:
    """A hand-written colour where the shared palette is the owner."""
    found: list[Finding] = []
    for path, raw in sorted(modules.items()):
        text = mask_test_items(raw)
        relative = (
            str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else str(path)
        )
        for match in colour_literals(text):
            found.append(
                (
                    "literal",
                    relative,
                    f"{relative}:{text.count(chr(10), 0, match.start()) + 1}: "
                    f"`{' '.join(match.group(0).split())}` is a colour literal; "
                    "read `theme()` or the contract palette instead",
                )
            )
    return found


def violations(
    tokens: str,
    modules: dict[pathlib.Path, str],
    accepted: dict[tuple[str, str], tuple[int, str]] | None = None,
) -> list[str]:
    """Every uncovered ladder finding of one token source and NSH module set."""
    accepter = ACCEPTED_LADDER if accepted is None else accepted
    return [
        message for _rule, _subject, message in covered(all_findings(tokens, modules), accepter)
    ]


def covered(
    findings: list[Finding], accepted: dict[tuple[str, str], tuple[int, str]]
) -> list[Finding]:
    """The findings no accepted entry covers, in order."""
    seen: dict[tuple[str, str], int] = {}
    fresh: list[Finding] = []
    for finding in findings:
        key = (finding[0], finding[1])
        count = accepted.get(key, (0, ""))[0]
        if seen.get(key, 0) < count:
            seen[key] = seen.get(key, 0) + 1
        else:
            fresh.append(finding)
    return fresh


def stale_inventory(
    findings: list[Finding],
    accepted: dict[tuple[str, str], tuple[int, str]] | None = None,
) -> list[str]:
    """Accepted entries that no longer occur: the list may only shrink."""
    accepter = ACCEPTED_LADDER if accepted is None else accepted
    live: dict[tuple[str, str], int] = {}
    for rule, subject, _message in findings:
        live[(rule, subject)] = live.get((rule, subject), 0) + 1
    notices: list[str] = []
    for key, (count, reason) in sorted(accepter.items()):
        if live.get(key, 0) < count:
            notices.append(
                f"ACCEPTED_LADDER entry {key[0]}:{key[1]} occurs "
                f"{live.get(key, 0)} time(s) now, {count} recorded: {reason}; "
                "delete or tighten it so the list keeps shrinking"
            )
    return notices


def nsh_modules(nsh: pathlib.Path = NSH) -> dict[pathlib.Path, str]:
    """Every shipped NSH module, tests excluded, as one text per file."""
    return {
        path: path.read_text(encoding="utf-8")
        for path in sorted(nsh.rglob("*.rs"))
        if not path.stem.endswith(("_tests", "_test")) and path.stem != "tests"
    }


def all_findings(
    tokens: str, modules: dict[pathlib.Path, str]
) -> list[Finding]:
    """Every finding before the ratchet, for the inventory's own check."""
    cores = core_palette(tokens)
    return (
        ladder_findings(cores)
        + control_findings(cores)
        + state_findings(cores, interaction_palette(tokens))
        + literal_findings(modules)
    )


def live_violations() -> list[str]:
    return violations(
        TOKENS.read_text(encoding="utf-8"),
        nsh_modules(),
    )


class GuardSelfTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tokens = TOKENS.read_text(encoding="utf-8")
        self.modules = nsh_modules()

    def findings(
        self,
        tokens: str | None = None,
        modules: dict[pathlib.Path, str] | None = None,
        accepted: dict[tuple[str, str], tuple[int, str]] | None = None,
    ) -> list[str]:
        return violations(
            self.tokens if tokens is None else tokens,
            self.modules if modules is None else modules,
            accepted,
        )

    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(live_violations(), [])

    def test_the_dark_ladder_is_the_published_three_rungs(self) -> None:
        cores = core_palette(self.tokens)
        self.assertIn("Dark", cores)
        canvas = cores["Dark"]["canvas"]
        sidebar = cores["Dark"]["sidebar"]
        card = cores["Dark"]["card"]
        self.assertLess(luminance(canvas), luminance(sidebar))
        self.assertLess(luminance(sidebar), luminance(card))

    def test_a_sunken_card_is_caught(self) -> None:
        planted = self.tokens.replace(
            "card: RgbaToken::rgb(0.115, 0.130, 0.150),",
            "card: RgbaToken::rgb(0.030, 0.030, 0.030),",
            1,
        )
        self.assertNotEqual(planted, self.tokens)
        found = self.findings(tokens=planted)
        self.assertTrue(any("does not run monotonically" in item for item in found), found)

    def test_a_rail_on_the_wrong_side_is_caught(self) -> None:
        planted = self.tokens.replace(
            "canvas: RgbaToken::rgb(0.040, 0.045, 0.055),\n            sidebar: RgbaToken::rgb(0.060, 0.068, 0.080),",
            "canvas: RgbaToken::rgb(0.040, 0.045, 0.055),\n            sidebar: RgbaToken::rgb(0.020, 0.020, 0.020),",
            1,
        )
        self.assertNotEqual(planted, self.tokens)
        found = self.findings(tokens=planted, accepted={})
        self.assertTrue(any("does not run monotonically" in item for item in found), found)

    def test_a_light_ladder_is_read_in_its_own_polarity(self) -> None:
        """A palette that descends is judged descending, not as a broken dark one."""
        descending = (
            "pub const fn skin_core(skin: ThemeSkin) -> SkinCorePalette {\n"
            "    match skin {\n"
            "        ThemeSkin::Light => SkinCorePalette {\n"
            "            canvas: RgbaToken::rgb(1.0, 1.0, 1.0),\n"
            "            sidebar: RgbaToken::rgb(0.8, 0.8, 0.8),\n"
            "            card: RgbaToken::rgb(0.5, 0.5, 0.5),\n"
            "            card_border: RgbaToken::rgba(0.0, 0.0, 0.0, 0.1),\n"
            "            control_bg: RgbaToken::rgba(0.0, 0.0, 0.0, 0.2),\n"
            "        },\n"
            "    }\n"
            "}\n"
        )
        cores = core_palette(descending)
        self.assertEqual(ladder_findings(cores), [])

    def test_an_invisible_control_is_caught(self) -> None:
        planted = self.tokens.replace(
            "control_bg: RgbaToken::rgba(1.0, 1.0, 1.0, 0.07),",
            "control_bg: RgbaToken::rgba(1.0, 1.0, 1.0, 0.0),",
            1,
        )
        self.assertNotEqual(planted, self.tokens)
        found = self.findings(tokens=planted)
        self.assertTrue(any("reads as the card" in item for item in found), found)

    def test_a_dead_hover_is_caught(self) -> None:
        planted = self.tokens.replace(
            "hover: RgbaToken::rgba(1.0, 1.0, 1.0, 0.08),",
            "hover: RgbaToken::rgba(1.0, 1.0, 1.0, 0.0),",
            1,
        )
        self.assertNotEqual(planted, self.tokens)
        found = self.findings(tokens=planted)
        self.assertTrue(any("hover wash reads as the card" in item for item in found), found)

    def test_a_pressed_that_reads_as_hover_is_caught(self) -> None:
        planted = self.tokens.replace(
            "pressed: RgbaToken::rgba(1.0, 1.0, 1.0, 0.14),",
            "pressed: RgbaToken::rgba(1.0, 1.0, 1.0, 0.08),",
            1,
        )
        self.assertNotEqual(planted, self.tokens)
        found = self.findings(tokens=planted)
        self.assertTrue(
            any("pressed wash reads as its hover" in item for item in found), found
        )

    def test_a_second_palette_in_ui_is_caught(self) -> None:
        planted = dict(self.modules)
        planted[UI] = (
            planted.get(UI, "")
            + "\nfn private_ground() -> Color {\n    Color::rgb(0.1, 0.2, 0.3)\n}\n"
        )
        found = self.findings(modules=planted)
        self.assertTrue(any("colour literal" in item for item in found), found)

    def test_a_page_hardcoding_the_scrim_is_caught(self) -> None:
        planted = dict(self.modules)
        path = NSH / "pages/planted.rs"
        planted[path] = "fn veil() -> Color {\n    Color::rgba(0, 0, 0, 128)\n}\n"
        found = self.findings(modules=planted)
        self.assertTrue(any("colour literal" in item for item in found), found)

    def test_a_token_conversion_is_not_a_second_palette(self) -> None:
        planted = dict(self.modules)
        path = NSH / "pages/planted.rs"
        planted[path] = (
            "fn convert(value: RgbaToken) -> Rgba {\n"
            "    Rgba { r: value.r, g: value.g, b: value.b, a: value.a }\n"
            "}\n"
        )
        self.assertEqual(self.findings(modules=planted), [])

    def test_a_stale_inventory_entry_is_reported(self) -> None:
        with self.subTest():
            notices = stale_inventory(
                [], {("ladder", "Forest"): (1, "no longer occurs")}
            )
        self.assertTrue(any("ACCEPTED_LADDER" in notice for notice in notices), notices)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=["report", "enforce"], default="report")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(GuardSelfTest)
        return 0 if unittest.TextTestRunner(verbosity=0).run(suite).wasSuccessful() else 1
    found = live_violations()
    for item in found:
        print(f"NSH-021 [{args.mode}]: {item}")
    for notice in stale_inventory(all_findings(TOKENS.read_text(encoding="utf-8"), nsh_modules())):
        print(f"NSH-021 [notice]: {notice}")
    print(
        f"nsh surface ladder guard: findings={len(found)} "
        f"accepted={sum(count for count, _ in ACCEPTED_LADDER.values())}"
    )
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
