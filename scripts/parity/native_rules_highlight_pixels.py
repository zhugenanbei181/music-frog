"""Measure a selected substring on real X11 pixels, not an entire rule/card."""

from collections import Counter
from dataclasses import dataclass
import math

from PIL import Image, ImageChops

EXPRESSION = "RULE-SET,willow-fixture,FORWARD,no-resolve"
FRAGMENT = "fixture"
QUERY = "fIxTuRe"


class Unproven(ValueError):
    """No repeatable visual witness for this exact substring."""


@dataclass(frozen=True)
class Reference:
    frame: Image.Image
    target: tuple[int, int, int, int]
    anchors: tuple[tuple[int, int, int, int], tuple[int, int, int, int]]
    background: tuple[int, int, int]
    decoys: tuple[tuple[int, int, int, int], ...]


def glyph_boxes(makebox, box, scale):
    """Tesseract boxes have a bottom origin; sample the original native pixels."""
    left, top, right, bottom = box
    glyphs = []
    for line in makebox.splitlines():
        fields = line.split()
        if len(fields) != 6 or len(fields[0]) != 1:
            raise Unproven("ambiguous Rules expression glyph coordinates")
        char, *coords = fields
        try:
            x0, y0, x1, y1, _ = map(int, coords)
        except ValueError as error:
            raise Unproven("malformed Rules expression glyph coordinates") from error
        glyphs.append((char, (left + x0 // scale, bottom - math.ceil(y1 / scale),
                             left + math.ceil(x1 / scale), bottom - y0 // scale)))
    if "".join(char for char, _ in glyphs).casefold() != EXPRESSION.casefold():
        raise Unproven("could not locate the complete original Rules expression on one painted line")
    if any(not (top <= y0 < y1 <= bottom and left <= x0 <= x1 <= right)
           for _, (x0, y0, x1, y1) in glyphs):
        raise Unproven("clipped Rules expression")
    return [coords for _, coords in glyphs]


def span(glyphs, token):
    start = EXPRESSION.index(token)
    coords = glyphs[start:start + len(token)]
    return (min(c[0] for c in coords), min(c[1] for c in coords),
            max(c[2] for c in coords), max(c[3] for c in coords))


def luminance(rgb):
    def linear(channel):
        value = channel / 255
        return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4
    return sum(coefficient * linear(channel) for coefficient, channel in zip((0.2126, 0.7152, 0.0722), rgb))


def contrast(first, second):
    dark, light = sorted((luminance(first), luminance(second)))
    return (light + 0.05) / (dark + 0.05)


def dominant(image):
    count, color = max(image.getcolors(image.width * image.height))
    return color, count


def reference(frame, glyphs, decoys=()):
    target = span(glyphs, FRAGMENT)
    left, right = span(glyphs, "willow"), span(glyphs, "FORWARD")
    bg, count = dominant(frame.crop(target))
    if (count <= (target[2] - target[0]) * (target[3] - target[1]) / 2
            or dominant(frame.crop(left))[0] != bg or dominant(frame.crop(right))[0] != bg):
        raise Unproven("initial substring and adjacent words did not share the same unmarked background")
    return Reference(frame, target, (left, right), bg, tuple(decoys))


def moved(box, dx, dy):
    x0, y0, x1, y1 = box
    return x0 + dx, y0 + dy, x1 + dx, y1 + dy


def patch_positions(frame, before, region, top):
    """Find unchanged painted ink below the search by bounded native translation."""
    sample = before.frame.crop(region)
    x0, y0 = region[:2]
    pick = frame.load()
    sample_pick = sample.load()
    signal = max(((x, y) for y in range(sample.height) for x in range(sample.width)),
                 key=lambda p: contrast(sample_pick[p], before.background))
    if contrast(sample_pick[signal], before.background) < 3:
        raise Unproven("a baseline rule marker was not readable enough to register")
    for y in range(top, frame.height - sample.height):
        dy = y - y0
        for dx in range(-3, 4):
            if x0 + dx < 0 or x0 + dx + sample.width > frame.width:
                continue
            if pick[x0 + dx + signal[0], y + signal[1]] != sample_pick[signal]:
                continue
            if not ImageChops.difference(frame.crop(moved(region, dx, dy)), sample).getbbox():
                yield dx, dy


def locate(frame, before, top):
    """Register the two nonmatching words at one row offset, never the search field."""
    if frame.size != before.frame.size:
        raise Unproven("native viewport changed since the unfiltered Rules row")
    left, right = before.anchors
    right_sample = before.frame.crop(right)
    matches = []
    for dx, dy in patch_positions(frame, before, left, top):
        # A split span can affect kerning; require the exact painted
        # right-side word on the same line.
        for right_dx in range(dx - 3, dx + 4):
            if not ImageChops.difference(frame.crop(moved(right, right_dx, dy)), right_sample).getbbox():
                matches.append((dx, right_dx, dy))
    if len(matches) != 1:
        raise Unproven(f"original Rules line could not be uniquely aligned with both neighbours ({len(matches)} matches)")
    return matches[0]


def narrowed(frame, before, top):
    locate(frame, before, top)
    if len(before.decoys) != 2 or any(next(patch_positions(frame, before, region, top), None) is not None
                                      for region in before.decoys):
        raise Unproven("could not establish that both nonmatching painted rules disappeared")


def highlighted(frame, before, top):
    dx, right_dx, dy = locate(frame, before, top)
    box = moved(before.target, dx, dy)
    crop = frame.crop(box)
    fill, count = dominant(crop)
    coverage = count / (crop.width * crop.height)
    if contrast(fill, before.background) < 1.5 or coverage < 0.5:
        raise Unproven(f"no distinct painted fill at the matching substring ({fill}, coverage {coverage:.2f})")

    # A whole-row tint or an adjacent underline/pill must not pass. Locate
    # the actual horizontal fill inside the glyph-derived substring bounds.
    x0, y0, x1, y1 = box
    get = frame.load()
    if not (x0 >= 8 and x1 + 8 <= frame.width):
        raise Unproven("matching fragment too close to the viewport edge")
    # Fill extends slightly above/below the OCR ink bounds. Include those
    # rows so filled columns containing a tall letter stem still register.
    fill_y = range(max(top, y0 - 2), min(frame.height, y1 + 2))
    columns = [x for x in range(x0 - 8, x1 + 8)
               if sum(get[x, y] == fill for y in fill_y) >= math.ceil(crop.height / 3)]
    if (len(columns) < crop.width * 0.85
            or not x0 - 4 <= columns[0] <= x0 + 4
            or not x1 - 5 <= columns[-1] <= x1 + 3):
        raise Unproven("painted fill is not confined to the glyph-identified matching substring")

    # Test on the original glyph ink mask. Underline/borders or nontext
    # colors cannot be mistaken for the contrasting matching text.
    src = before.frame.crop(before.target)
    ink_points = [(x, y) for y in range(src.height) for x in range(2, src.width - 2)
                  if contrast(src.getpixel((x, y)), before.background) >= 4.5]
    lo, hi = sorted((0, right_dx - dx))
    ink_matches = []
    for shift in range(lo - 1, hi + 2):
        inks = []
        for x, y in ink_points:
            color = get[x0 + x + shift, y0 + y]
            if contrast(color, fill) >= 4.5:
                inks.append(color)
        if inks:
            ink, solid = Counter(inks).most_common(1)[0]
            ink_matches.append((len(inks), solid, ink))
    if not ink_matches or len(ink_points) < 16:
        raise Unproven("no individually legible native ink on the original matching glyphs")
    overlap, solid, ink = max(ink_matches)
    if overlap / len(ink_points) < 0.6 or solid < 6:
        raise Unproven("high-contrast pixels do not follow the original glyph shapes")
    return {"matched_fragment": FRAGMENT, "target_box": box, "fill_columns": [columns[0], columns[-1]],
            "unfiltered_background_rgb": before.background, "matching_fill_rgb": fill, "ink_rgb": ink,
            "ink_fill_contrast": round(contrast(ink, fill), 3), "fill_coverage": round(coverage, 3),
            "glyph_overlap": round(overlap / len(ink_points), 3), "unmatched_neighbours_identical": True}


def restored(frame, before, top):
    dx, right_dx, dy = locate(frame, before, top)
    box = moved(before.target, dx, dy)
    if dx != right_dx or ImageChops.difference(frame.crop(box), before.frame.crop(before.target)).getbbox():
        raise Unproven("Clear did not restore the exact unmarked substring pixels")
    return {"target_box": box, "unmarked_pixels_restored": True}
