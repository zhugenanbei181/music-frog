#!/usr/bin/env python3
"""NSH-020: a national flag is a 4:3 full-bleed rectangle with square corners.

The Slint receipt that started this rule (SLINT-020) showed the Hong Kong flag
as a red medallion: a rounded container around rectangular artwork reads as a
medal whatever the radius is. The NSH surface draws flags through one helper,
`flag_plate(code, plate_label, side)` in `components/ui_widgets.rs`, whose plate
height is the artwork's own 4:3 ratio (`const fn flag_plate_height`). A
resolved flag is the whole visual - square corners, no clip, no border - and
only the missing-flag fallback paints a ground, on the same rectangle.

The shared flag family has one owner: `crates/infiltrator-shared/src/
country_flags.rs` answers "which flag identifies this node", and
`crates/infiltrator-shared/assets/flags/` holds the artwork the shared asset
catalogue (`assets/asset-catalog.json`) registers as `flag.<code>` / variant
`source`. A surface never keeps its own flag inventory.

The rules this guard holds:

1. the plate's aspect is the artwork's own 4:3, read from the helper's
   arithmetic - the guard parses `side * a / b` and compares `a / b` to the
   3/4 the inventory's 640x480 viewBox carries, so it holds no second copy of
   the ratio;
2. `flag_plate` takes its height from that one helper, draws no corner and no
   clip, and both branches (resolved flag, code fallback) paint the same
   rectangle;
3. no NSH call site wraps a flag in a container that declares a corner: the
   receiver chain of the `.child(flag_plate(...))` call carries no
   `.rounded(...)`;
4. the asset family is complete and exact against the catalogue: every
   `flag.*` source record has its `flags/<code>.svg`, every `flags/*.svg` is
   catalogued, and the counts agree;
5. every code `country_flags.rs` embeds is catalogued and points at its own
   asset file, so the Rust matcher cannot resolve a flag the family lacks.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys
import unittest
import unittest.mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from rust_syntax import mask_comments, mask_noncode  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
NSH = ROOT / "crates/infiltrator-nsh/src"
WIDGETS = NSH / "components/ui_widgets.rs"
FLAGS = ROOT / "crates/infiltrator-shared/assets/flags"
CATALOGUE = ROOT / "crates/infiltrator-shared/assets/asset-catalog.json"
COUNTRY_FLAGS = ROOT / "crates/infiltrator-shared/src/country_flags.rs"

# The one flag painter of this surface.
FLAG_CALL = re.compile(r"\bflag_plate\s*\(")
# The aspect helper and the arithmetic it is allowed to hold.
PLATE_HEIGHT = re.compile(
    r"const\s+fn\s+flag_plate_height\s*\(\s*side\s*:\s*f32\s*\)\s*->\s*f32\s*\{([^}]*)\}"
)
RATIO = re.compile(r"side\s*\*\s*([0-9.]+)\s*/\s*([0-9.]+)")
# The aspect the shared artwork carries: the catalogue's SVGs are 640x480.
ARTWORK_ASPECT = 480.0 / 640.0
# A `.child(` call, whose receiver is the container a flag is handed to.
CHILD_CALL = re.compile(r"\.\s*child\s*\(")
# A builder method that gives its element a corner.
CORNER_METHOD = re.compile(r"(?:rounded|radius|corner|border_radius)")
# The Rust matcher's embedded inventory: code -> the file it includes.
EMBEDDED = re.compile(
    r'"([A-Z]{2})"\s*=>\s*include_bytes!\("\.\./assets/flags/([a-z]{2})\.svg"\)'
)
# A raw colour or corner written inside the plate helper itself.
PLATE_CORNER = re.compile(r"\.\s*(?:rounded|clip)\s*\(")


def match_paren(text: str, opening: int) -> int:
    """Index of the `)` that closes the `(` at `opening`."""
    depth = 0
    index = opening
    while index < len(text):
        char = text[index]
        if char == '"':
            index += 1
            while index < len(text) and text[index] != '"':
                if text[index] == "\\":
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


def match_brace(text: str, opening: int) -> int:
    """Index of the `}` that closes the `{` at `opening`."""
    depth = 0
    index = opening
    while index < len(text):
        char = text[index]
        if char == '"':
            index += 1
            while index < len(text) and text[index] != '"':
                if text[index] == "\\":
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


def function_body(text: str, signature: str) -> str:
    """The brace body of the function whose signature matches `signature`."""
    match = re.search(signature, text)
    if match is None:
        return ""
    brace = text.find("{", match.end())
    if brace < 0:
        return ""
    end = match_brace(text, brace)
    return text[brace : end + 1] if end > 0 else ""


def relative(path: pathlib.Path) -> str:
    """The path as the tree names it, whether it lives under the repo or not."""
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def match_open(text: str, closing: int, opener: str = "(", closer: str = ")") -> int:
    """Index of the `(` that opens the `)` at `closing`, nesting counted."""
    depth = 0
    index = closing
    while index >= 0:
        char = text[index]
        if char == closer:
            depth += 1
        elif char == opener:
            depth -= 1
            if depth == 0:
                return index
        index -= 1
    return -1


def receiver_methods(text: str, position: int) -> list[str]:
    """The builder methods applied to the receiver of the `.child` holding `position`.

    The container of a flag is the receiver of the child call the flag is an
    argument of - not any ancestor: a rounded button around a whole row does
    not round the plate, but a rounded view between them does. Only the
    chain's own segments are read; a method call inside an argument (a sibling
    element handed to an earlier `.child`) is skipped with its arguments, so
    its corner is never read as the plate's container.
    """
    enclosing = None
    for call in CHILD_CALL.finditer(text, 0, position):
        opening = call.end() - 1
        if match_paren(text, opening) >= position:
            enclosing = call
    if enclosing is None:
        return []
    methods: list[str] = []
    index = enclosing.start() - 1
    while index >= 0:
        char = text[index]
        if char == ")":
            opening = match_open(text, index)
            if opening < 0:
                break
            start = opening
            while start > 0 and (text[start - 1].isalnum() or text[start - 1] == "_"):
                start -= 1
            methods.append(text[start:opening])
            index = start - 1
        elif char in ";{,(":
            break
        elif char.isalnum() or char == "_":
            start = index
            while start > 0 and (text[start - 1].isalnum() or text[start - 1] == "_"):
                start -= 1
            index = start - 1
        else:
            index -= 1
    return methods


def aspect_findings(widgets: str) -> list[str]:
    """The plate is 4:3 from one helper, and the helper paints one rectangle."""
    found: list[str] = []
    where = relative(WIDGETS)
    match = PLATE_HEIGHT.search(widgets)
    if match is None:
        return [
            f"{where}: the 4:3 plate height helper is gone; a flag has no second "
            "aspect source"
        ]
    ratio = RATIO.search(match.group(1))
    if ratio is None:
        found.append(
            f"{where}: flag_plate_height no longer states `side * a / b`; "
            "the aspect must stay one readable arithmetic"
        )
    else:
        numerator, denominator = float(ratio.group(1)), float(ratio.group(2))
        if denominator == 0.0 or abs(numerator / denominator - ARTWORK_ASPECT) > 1e-6:
            found.append(
                f"{where}: the plate is {numerator:g}:{denominator:g}, not the "
                f"artwork's 4:3 ({ARTWORK_ASPECT:.3f}); a flag is a full-bleed "
                "rectangle"
            )
    body = function_body(widgets, r"fn\s+flag_plate\s*\(")
    if not body:
        found.append(f"{where}: flag_plate is missing; the surface has no one flag painter")
        return found
    if "flag_plate_height(side)" not in body:
        found.append(
            f"{where}: flag_plate no longer takes its height from "
            "flag_plate_height(); the aspect has a second source"
        )
    if PLATE_CORNER.search(body):
        found.append(
            f"{where}: flag_plate declares a corner or a clip; a resolved flag is "
            "the whole visual and a rounded container reads as a medallion"
        )
    if re.search(r"\*\s*3\.0?\s*/\s*4", body):
        found.append(
            f"{where}: flag_plate repeats the 4:3 arithmetic beside the helper; "
            "one aspect source"
        )
    return found


def call_site_findings(call_sites: dict[pathlib.Path, str]) -> list[str]:
    """No container that holds a flag declares a corner."""
    found: list[str] = []
    for path, text in sorted(call_sites.items()):
        code = mask_noncode(mask_comments(text))
        for call in FLAG_CALL.finditer(code):
            corners = [
                method
                for method in receiver_methods(code, call.start())
                if CORNER_METHOD.fullmatch(method)
            ]
            if corners:
                line = code.count("\n", 0, call.start()) + 1
                found.append(
                    f"{relative(path)}:{line}: the container around a flag "
                    f"declares a corner (`.{corners[0]}(...)`); a flag-holding "
                    "container has no radius (a rounded rectangle around a flag "
                    "is the medallion look)"
                )
    return found


def catalogue_codes(catalogue: dict) -> list[str]:
    """The flag codes the shared catalogue registers as source artwork.

    The catalogue names a flag `flag.<code>` in the owner's lowercase ISO
    spelling; the Rust matcher keys on the uppercase one. The guard compares
    in the matcher's spelling so one family has one set of names.
    """
    return [
        str(record["id"]).removeprefix("flag.").upper()
        for record in catalogue.get("assets", [])
        if str(record.get("id", "")).startswith("flag.")
        and record.get("variant", "source") == "source"
    ]


def inventory_findings(codes: list[str], assets: dict[str, str]) -> list[str]:
    """The asset family is exactly the catalogue, with no gap and no orphan."""
    found: list[str] = []
    if len(set(codes)) != len(codes):
        found.append("the shared catalogue registers a flag code twice")
    catalogued = set(codes)
    present = set(assets)
    missing = sorted(catalogued - present)
    orphan = sorted(present - catalogued)
    if missing:
        found.append(
            f"the flag family is missing {len(missing)} catalogued asset(s): "
            f"{', '.join(missing[:8])}"
        )
    if orphan:
        found.append(
            f"the flag family carries {len(orphan)} uncatalogued asset(s): "
            f"{', '.join(orphan[:8])}"
        )
    if len(codes) != len(assets):
        found.append(
            f"the flag family holds {len(assets)} file(s) but the catalogue "
            f"registers {len(codes)}; one inventory"
        )
    return found


def embedded_findings(rust: str, codes: list[str]) -> list[str]:
    """Every embedded code is catalogued and includes its own file."""
    found: list[str] = []
    where = relative(COUNTRY_FLAGS)
    pairs = EMBEDDED.findall(mask_comments(rust))
    if not pairs:
        return [f"{where}: the flag matcher embeds no artwork"]
    for code, path_code in pairs:
        if code.lower() != path_code:
            found.append(
                f"{where}: {code} includes flags/{path_code}.svg; a code may not "
                "paint another country"
            )
        if code not in codes:
            found.append(
                f"{where}: {code} is embedded but the shared catalogue does not "
                f"register flag.{code}"
            )
    if len({code for code, _ in pairs}) != len(pairs):
        found.append(f"{where}: the flag matcher embeds one code twice")
    return found


def violations(
    widgets: str,
    call_sites: dict[pathlib.Path, str],
    catalogue: dict,
    assets: dict[str, str],
    country_flags: str,
) -> list[str]:
    """Every flag-shape finding of one NSH tree and one shared inventory."""
    codes = catalogue_codes(catalogue)
    return (
        aspect_findings(mask_noncode(mask_comments(widgets)))
        + call_site_findings(call_sites)
        + inventory_findings(codes, assets)
        + embedded_findings(country_flags, codes)
    )


def flag_assets(directory: pathlib.Path = FLAGS) -> dict[str, str]:
    """The flag artwork on disk: code -> file name."""
    return {
        path.stem.upper(): path.name
        for path in sorted(directory.glob("*.svg"))
    }


def nsh_call_sites(nsh: pathlib.Path = NSH) -> dict[pathlib.Path, str]:
    """Every NSH module that may hold a flag, tests excluded."""
    sites: dict[pathlib.Path, str] = {}
    for path in sorted(nsh.rglob("*.rs")):
        if path.stem.endswith(("_tests", "_test")) or path.stem == "tests":
            continue
        text = path.read_text(encoding="utf-8")
        if FLAG_CALL.search(mask_noncode(mask_comments(text))):
            sites[path] = text
    return sites


def live_violations() -> list[str]:
    return violations(
        WIDGETS.read_text(encoding="utf-8"),
        nsh_call_sites(),
        json.loads(CATALOGUE.read_text(encoding="utf-8")),
        flag_assets(),
        COUNTRY_FLAGS.read_text(encoding="utf-8"),
    )


class GuardSelfTest(unittest.TestCase):
    def setUp(self) -> None:
        self.widgets = WIDGETS.read_text(encoding="utf-8")
        self.sites = nsh_call_sites()
        self.catalogue = json.loads(CATALOGUE.read_text(encoding="utf-8"))
        self.assets = flag_assets()
        self.rust = COUNTRY_FLAGS.read_text(encoding="utf-8")

    def findings(
        self,
        widgets: str | None = None,
        call_sites: dict[pathlib.Path, str] | None = None,
        catalogue: dict | None = None,
        assets: dict[str, str] | None = None,
        rust: str | None = None,
    ) -> list[str]:
        return violations(
            self.widgets if widgets is None else widgets,
            self.sites if call_sites is None else call_sites,
            self.catalogue if catalogue is None else catalogue,
            self.assets if assets is None else assets,
            self.rust if rust is None else rust,
        )

    def test_live_tree_is_clean(self) -> None:
        self.assertEqual(live_violations(), [])

    def test_the_plate_is_the_artworks_own_4_3(self) -> None:
        """The aspect comes from the source arithmetic, not a guard constant."""
        match = PLATE_HEIGHT.search(self.widgets)
        assert match is not None
        ratio = RATIO.search(match.group(1))
        assert ratio is not None
        self.assertAlmostEqual(float(ratio.group(1)) / float(ratio.group(2)), 3 / 4)

    def test_a_square_plate_is_caught(self) -> None:
        planted = self.widgets.replace("side * 3.0 / 4.0", "side * 1.0 / 1.0", 1)
        self.assertNotEqual(planted, self.widgets)
        self.assertTrue(
            any("not the artwork's 4:3" in item for item in self.findings(widgets=planted)),
            self.findings(widgets=planted),
        )

    def test_a_second_aspect_in_the_painter_is_caught(self) -> None:
        planted = self.widgets.replace(
            ".h(px(height))",
            ".h(px(side * 3.0 / 4.0))",
            1,
        )
        self.assertNotEqual(planted, self.widgets)
        found = self.findings(widgets=planted)
        self.assertTrue(any("one aspect source" in item for item in found), found)

    def test_a_rounded_plate_helper_is_caught(self) -> None:
        planted = self.widgets.replace(
            ".w(px(side))\n            .h(px(height))\n            .child(svg(",
            ".w(px(side))\n            .h(px(height))\n            .rounded(px(4.0))\n            .child(svg(",
            1,
        )
        self.assertNotEqual(planted, self.widgets)
        found = self.findings(widgets=planted)
        self.assertTrue(any("corner or a clip" in item for item in found), found)

    def test_a_rounded_container_around_a_flag_is_caught(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    view().rounded(px(999.0)).child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        found = self.findings(call_sites={ROOT / "planted.rs": text})
        self.assertTrue(any("declares a corner" in item for item in found), found)

    def test_a_rounded_sibling_is_not_the_flags_container(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    view().child(\n"
            "        button().rounded(px(999.0)).child(text(\"x\")),\n"
            "    ).child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        self.assertEqual(self.findings(call_sites={ROOT / "planted.rs": text}), [])

    def test_a_comment_mentioning_a_corner_does_not_count(self) -> None:
        text = (
            "fn row() -> impl IntoElement {\n"
            "    // never .rounded(px(999.0)) around flag_plate\n"
            "    view().child(flag_plate(code, plate, 22.0))\n"
            "}\n"
        )
        self.assertEqual(self.findings(call_sites={ROOT / "planted.rs": text}), [])

    def test_a_missing_asset_is_caught(self) -> None:
        planted = dict(self.assets)
        planted.pop("HK")
        found = self.findings(assets=planted)
        self.assertTrue(any("missing" in item for item in found), found)

    def test_an_uncatalogued_asset_is_caught(self) -> None:
        planted = dict(self.assets)
        planted["ZZ"] = "zz.svg"
        found = self.findings(assets=planted)
        self.assertTrue(any("uncatalogued" in item for item in found), found)

    def test_an_embedded_code_the_catalogue_lacks_is_caught(self) -> None:
        planted = self.rust.replace(
            '"HK" => include_bytes!("../assets/flags/hk.svg"),',
            '"HK" => include_bytes!("../assets/flags/hk.svg"),\n        '
            '"ZZ" => include_bytes!("../assets/flags/zz.svg"),',
            1,
        )
        self.assertNotEqual(planted, self.rust)
        found = self.findings(rust=planted)
        self.assertTrue(any("does not register flag.ZZ" in item for item in found), found)

    def test_a_code_painting_another_country_is_caught(self) -> None:
        planted = self.rust.replace(
            '"HK" => include_bytes!("../assets/flags/hk.svg"),',
            '"HK" => include_bytes!("../assets/flags/cn.svg"),',
            1,
        )
        found = self.findings(rust=planted)
        self.assertTrue(any("may not paint another country" in item for item in found), found)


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
        print(f"NSH-020 [{args.mode}]: {item}")
    print(f"nsh flag shape guard: findings={len(found)}")
    return 1 if found and args.mode == "enforce" else 0


if __name__ == "__main__":
    sys.exit(main())
