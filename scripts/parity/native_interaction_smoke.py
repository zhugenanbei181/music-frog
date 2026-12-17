#!/usr/bin/env python3
"""Drive real Linux NSH/Slint windows against a disposable local profile catalog.

This is product interaction smoke, not a parity certificate or a runtime/TUN test.
Only authenticated X11 loopback is inherited by the products. No downloads.
"""
from __future__ import annotations

import argparse
import csv
from dataclasses import dataclass
from datetime import datetime, timezone
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageOps

import capture_native_smoke as native
from surface_catalogue import SURFACE_PACKAGES

ROOT = native.ROOT
PROFILE_NAMES = ("Juniper", "Redwood")
WORKSPACE = "workspace"
NSH_IMPORT = "nsh-import"
SLINT_PALETTE_SHORTCUT = "slint-palette-shortcut"
PALETTE_LABEL = "Open Command Palette"
SLINT_SHORTCUT_CHECKS = {
    "idle-title-bar-without-preview",
    "ctrl-k-opens-real-preview",
    "preview-accepts-typing-without-refocus",
    "rules-search-has-keyboard-focus",
    "rules-ctrl-k-preserves-page-and-query",
    "rules-search-keeps-focus-for-subsequent-typing",
    "shortcut-preview-leaves-fixture-catalog-unchanged",
}
DEFAULT_OBSERVE_TIMEOUT = 7.0
# No providers, external nodes, TUN or automatic geodata retrieval.
SAFE_PROFILE = native.PROFILE + b"geodata-mode: false\ngeo-auto-update: false\ntun:\n  enable: false\n"
TARGETS = {"x86_64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu"}
PLANS = {
    "nsh": {
        "nav": ("Profiles",),
        "add": ("Import from URL file or clipboard",),
        "form": ("Profile Name",),
        "modal_marker": "Cancel",
        "modal_action": "Import from file",
    },
    "slint": {
        "nav": ("Profiles", "Configuration", "Config"),
        "add": ("Add profile", "Add configuration"),
        "form": ("Profile name optional", "Profile name", "Subscription URL"),
        "modal_marker": "Subscription URL",
    },
}


class NotObserved(Exception):
    """The required visible or persisted outcome was not established."""


def normalize(text):
    return " ".join(re.findall(r"[a-z0-9]+", text.casefold()))


@dataclass(frozen=True)
class Word:
    text: str
    line: tuple[str, str, str]
    x: int
    y: int
    w: int
    h: int

    @property
    def center(self):
        return self.x + self.w // 2, self.y + self.h // 2


def read_words(tsv, offset=(0, 0), scale=2):
    words = []
    # OCR text can contain an unmatched quotation mark; Tesseract TSV
    # does not use CSV quoting and every physical row stays separate.
    for row in csv.DictReader(io.StringIO(tsv), delimiter="\t", quoting=csv.QUOTE_NONE):
        if row["level"] != "5" or not row["text"].strip() or float(row["conf"]) < 30:
            continue
        x, y, w, h = (int(row[key]) // scale for key in ("left", "top", "width", "height"))
        words.append(Word(row["text"], tuple(row[key] for key in ("block_num", "par_num", "line_num")),
                          x + offset[0], y + offset[1], w, h))
    return words


def matching_spans(words, label):
    """Consecutive tokens of one OCR line; never concatenate other controls."""
    target = normalize(label)
    count = len(target.split())
    for index in range(len(words) + 1 - count):
        chunk = words[index:index + count]
        if len({w.line for w in chunk}) != 1:
            continue
        if normalize(" ".join(w.text for w in chunk)) == target:
            yield chunk


def match(words, label):
    for chunk in matching_spans(words, label):
        first, last = chunk[0], chunk[-1]
        yield first.x + (last.x + last.w - first.x) // 2, first.center[1]


def find_one(words, labels):
    for label in labels:
        points = list(match(words, label))
        if len(points) == 1:
            return label, points[0]
    return None


def viewport_geometry(window, env):
    return native.window_size(native.run(["xwininfo", "-id", window], env).stdout)


def find_at(frame, labels):
    return any(any(match(frame, label)) for label in labels)


def require_physical_loopback():
    native.require_loopback_namespace()
    # The provider exposing a proxy via environment variables is not routing.
    # Reject any actual non-loopback route. No packet or DNS lookup is sent.
    v4 = Path("/proc/net/route").read_text().splitlines()[1:]
    v6 = Path("/proc/net/ipv6_route").read_text().splitlines()
    if any(row.split()[0] != "lo" for row in v4 if row.strip()) or any(
            row.split()[-1] != "lo" for row in v6 if row.strip()):
        raise ValueError("offline smoke requires routes confined to loopback")


def locked_asset(binary, root=ROOT):
    lock = json.loads((root / "packaging/mihomo-assets.json").read_text())
    matches = [a for a in lock["assets"] if a["target"] == TARGETS.get(platform.machine())]
    if len(matches) != 1:
        raise ValueError("no unique pinned Linux Mihomo asset for this host")
    digest = native.product_build.digest(binary)
    if digest != matches[0]["binary_sha256"]:
        raise ValueError("Mihomo fixture is not the checkout's locked executable")
    return {"version": lock["version"], "sha256": digest, "execution": "only -v"}


def stage_product(product, kernel, scratch, expected):
    scratch.mkdir(mode=0o700)
    binary = scratch / product["binary_path"].name
    shutil.copyfile(product["binary_path"], binary)
    binary.chmod(0o500)
    if native.product_build.digest(binary) != product["binary_sha256"]:
        raise ValueError("product changed while staging")
    verified = scratch / "locked-mihomo"
    shutil.copyfile(kernel, verified)
    verified.chmod(0o500)
    if native.product_build.digest(verified) != expected:
        raise ValueError("Mihomo changed while staging")
    # Production stages the package sidecar under MIHOMO_HOME. This gate follows
    # the copied script too and makes even accidental Core starts impossible.
    gate = scratch / "mihomo"
    gate.write_text(
        '#!/bin/sh\n'
        'if [ "$#" -ne 1 ] || [ "$1" != "-v" ]; then\n'
        '  echo "offline fixture refuses to start Mihomo" >&2\n'
        '  exit 64\n'
        'fi\n'
        f'exec {shlex.quote(str(verified))} -v\n',
        encoding="utf-8",
    )
    gate.chmod(0o500)
    return {**product, "binary_path": binary}


def fixture(env):
    native.settings_fixture(env)
    profiles = Path(env["MIHOMO_HOME"]) / "configs/engines/mihomo"
    for name in ("default", *PROFILE_NAMES):
        (profiles / f"{name}.yaml").write_bytes(SAFE_PROFILE)


def catalog_readback(home):
    folder = home / "configs/engines/mihomo"
    documents = {p.name: native.product_build.digest(p) for p in folder.glob("*.yaml")}
    try:
        selection = json.loads((home / "configs/active-profile-reference.json").read_text())["selection"]
    except FileNotFoundError:
        selection = None
    return {"documents": documents, "selection": selection}


class Desktop:
    def __init__(self, process, window, env, observe_timeout=DEFAULT_OBSERVE_TIMEOUT):
        self.process, self.window, self.env = process, window, env
        self.observe_timeout = observe_timeout
        self.last_frame_sha256 = None
        self.last_frame_size = None
        self.last_business_body_dominant_fraction = None
        self.focus()

    def input(self, *args):
        native.run(["xdotool", *args], self.env, timeout=6)

    def focus(self):
        self.input("windowfocus", "--sync", self.window)

    def click(self, point):
        # XTEST, not an in-process callback or a fabricated redraw.
        self.focus()
        self.input("mousemove", "--window", self.window, *map(str, point), "click", "1")

    def type_chars(self, text):
        self.input("type", "--clearmodifiers", "--delay", "35", text)

    def text(self, text):
        self.input("key", "--clearmodifiers", "ctrl+a")
        if text:
            self.type_chars(text)
        else:
            self.input("key", "--clearmodifiers", "BackSpace")

    def resize(self, viewport):
        width, height = native.VIEWPORTS[viewport]
        self.input("windowsize", self.window, str(width), str(height))
        self.wait(lambda: viewport_geometry(self.window, self.env) == (width, height),
                  f"X window geometry {width}x{height}")
        # Actual paint is verified by the subsequent OCR checks.
        time.sleep(0.35)

    def wait(self, check, description, timeout=None):
        if timeout is None:
            timeout = self.observe_timeout
        try:
            return native.await_value(check, self.process, description, timeout=timeout)
        except (TimeoutError, ValueError) as error:
            raise NotObserved(str(error)) from error

    def frame(self):
        try:
            raw = subprocess.run(["import", "-silent", "-window", self.window, "png:-"],
                                 env=self.env, check=True, capture_output=True,
                                 timeout=self.observe_timeout).stdout
        except subprocess.TimeoutExpired as error:
            raise NotObserved(f"native frame capture timed out after {self.observe_timeout:g}s") from error
        self.last_frame_sha256 = hashlib.sha256(raw).hexdigest()
        image = Image.open(io.BytesIO(raw))
        self.last_frame_size = image.size
        return image

    def recognize(self, png, page_mode, *formats):
        # OCR runs in its own process; keep it bounded when offline builders
        # share the same machine. Do not expose this environment to the app.
        env = {**self.env, "OMP_THREAD_LIMIT": "1"}
        try:
            result = subprocess.run(["tesseract", "stdin", "stdout", "-l", "eng", "--psm", page_mode, *formats],
                                    input=png, env=env, check=True, capture_output=True,
                                    timeout=self.observe_timeout)
        except subprocess.TimeoutExpired as error:
            raise NotObserved(f"Tesseract readback timed out after {self.observe_timeout:g}s") from error
        return result.stdout.decode("utf-8")

    def see(self, region="body"):
        with self.frame() as image:
            width, height = image.size
            scale = 2
            if region == "nav":
                box = (0, 0, min(242, width // 3), height)
            elif region == "body":
                box = ((70 if width < 840 else 180), 0, width, height)
                business = image.convert("RGB").crop((width // 3, 100, width - 8, height - 12))
                pixels = business.width * business.height
                colors = business.getcolors(pixels)
                self.last_business_body_dominant_fraction = round(max(count for count, _ in colors) / pixels, 6)
            elif region == "chrome":
                # Only the inert brand, not the title-bar Search or controls.
                box = (0, 0, min(180, width // 3), min(55, height))
                scale = 4
            elif region == "nsh-dialog":
                # Exclude the dimmed catalog behind the centered import modal.
                box = (max(0, (width - 556) // 2), max(0, (height - 335) // 2),
                       min(width, (width + 556) // 2), min(height, (height + 335) // 2))
                scale = 3
            else:
                raise ValueError("unknown visual recognition region")
            field = ImageOps.autocontrast(image.crop(box).convert("L"))
            out = io.BytesIO()
            field.resize((field.width * scale, field.height * scale), Image.Resampling.LANCZOS).save(out, format="PNG")
        return read_words(self.recognize(out.getvalue(), "11", "tsv"), box[:2], scale)

    def field_box(self, label):
        def locate():
            spans = list(matching_spans(self.see("nsh-dialog"), label))
            if len(spans) == 1:
                first = spans[0][0]
                x, y = first.x + 11, first.center[1] + 22
                # Input renders on the line immediately below its name.
                # Exclude the border/caret chrome so OCR can read actual text.
                return x, y, x + 230, y + 20
            return None
        return self.wait(locate, f"visible dedicated import label: {label}")

    def field_text(self, box):
        with self.frame() as image:
            line = image.crop(box).convert("L")
            line = ImageOps.invert(ImageOps.autocontrast(line))
            line = ImageOps.expand(line.resize((line.width * 4, line.height * 4)), 16, 255)
            buf = io.BytesIO()
            line.save(buf, format="PNG")
        return self.recognize(buf.getvalue(), "7").strip().casefold()

    def find(self, labels, region="body"):
        return self.wait(lambda: find_one(self.see(region), labels),
                         f"unique on-screen control: {' / '.join(labels)}")

    def visible(self, present, absent=(), region="body"):
        def seen():
            words = self.see(region)
            return all(find_at(words, (name,)) for name in present) and not find_at(words, absent)
        self.wait(seen, f"visible {', '.join(present)}; absent {', '.join(absent) or '(none)'}")


def slint_draft_strip(chunk):
    # Read the actual pixels in the field, not reminders or mirrored queries
    # elsewhere on the page. Both draft controls are on the left of the body.
    return (max(0, chunk[0].x - 4), min(w.y for w in chunk) - 4,
            chunk[0].x + 156, max(w.y + w.h for w in chunk) + 5)


def slint_palette_prompt(words, read_field=None):
    shell = list(matching_spans(words, "Shell"))
    labels = sorted(matching_spans(words, PALETTE_LABEL), key=lambda chunk: chunk[0].center[1])
    if len(shell) != 1:
        return None
    if len(labels) == 2 and labels[1][0].y - labels[0][0].y >= 19:
        # The actual input prompt and separate rendered panel heading are
        # distinct pixels, even though both use the same localized resource.
        return slint_draft_strip(labels[0])
    if len(labels) != 1 or read_field is None:
        return None

    # The larger workbench title is often easier for whole-window OCR
    # than the small draft prompt near the blinking caret. If the body read
    # sees the heading/summary only, crop the separate field above it and
    # still require its actual placeholder, not a second copy of the title.
    heading = labels[0][0]
    summaries = list(matching_spans(words, "quick commands"))
    if (heading.y - shell[0][0].y < 80
            or len(summaries) != 1 or not 0 < summaries[0][0].y - heading.y <= 55):
        return None
    strip = (heading.x - 8, heading.y - 65, heading.x + 183, heading.y - 39)
    return strip if normalize(read_field(strip)) == normalize(PALETTE_LABEL) else None


def slint_palette_shortcut(viewport, desktop, home):
    result = {"surface": "slint", "viewport": viewport, "checks": [], "inputs": []}
    pane = {}
    rules_prompt = "Search rules"
    rules_heading = "Runtime rules"

    def record(name, action):
        try:
            details = action() or {}
        except NotObserved as error:
            result["checks"].append({"step": name, "status": "not-observed", "detail": str(error),
                                     "last_frame_sha256": desktop.last_frame_sha256})
            return False
        result["checks"].append({"step": name, "status": "observed", **details,
                                 "last_frame_sha256": desktop.last_frame_sha256})
        return True

    def click(label, region):
        _, point = desktop.find((label,), region)
        desktop.click(point)
        result["inputs"].append({"click": label, "xy": point})

    def shortcut(source):
        desktop.input("key", "--clearmodifiers", "ctrl+k")
        result["inputs"].append({"key": "Ctrl+K", "source": source})

    def exact_draft(box, value):
        desktop.wait(lambda: normalize(desktop.field_text(box)) == value, f"only {value} in the original visible field")
        return {"visible_draft": value}

    def idle():
        desktop.resize(viewport)
        click("Lumen", "chrome")
        # These are the actually painted desktop and compact idle headings,
        # not the internal "Home" route or the left navigation label.
        heading = "Overview" if viewport == "standard" else "Dashboard"
        # A painted fixture name witnesses the first owner projection; the
        # static home shell/egress placeholder alone can precede that read.
        desktop.visible((heading, "Egress IP has not been observed", "default"), (PALETTE_LABEL,))
        return {"inert_chrome_click": True, "idle_heading": heading, "fixture_profile_painted": True}

    def open_preview():
        shortcut("idle title bar")
        pane["palette"] = desktop.wait(lambda: slint_palette_prompt(desktop.see(), desktop.field_text),
                                       "separate painted palette input and preview panel")
        return {"input_strip": pane["palette"]}

    def type_in_preview():
        desktop.type_chars("cedar")
        result["inputs"].append({"type_without_refocus": "cedar", "target": "palette"})
        return exact_draft(pane["palette"], "cedar")

    def read_rules_prompt(mode):
        words = desktop.see()
        if desktop.last_frame_size != native.VIEWPORTS[mode]:
            return None
        if not find_at(words, (rules_heading,)) or find_at(words, (PALETTE_LABEL,)):
            return None
        prompts = list(matching_spans(words, rules_prompt))
        return slint_draft_strip(prompts[0]) if len(prompts) == 1 else None

    def focus_rules():
        # Compact rail can be icon-only. Navigate by the actual label at
        # standard width, then prove the search itself at the requested width.
        if viewport == "compact":
            desktop.resize("standard")
        click("Rules", "nav")
        wide = desktop.wait(lambda: read_rules_prompt("standard"),
                            "live Rules body and unique visible Search rules input at standard width")
        if viewport == "compact":
            desktop.resize(viewport)

            def compact_prompt():
                # X11 can report the new geometry before Slint replaces
                # the old layout pixels. Require the measured field to move
                # left with the compact rail, not just a resized X drawable.
                box = read_rules_prompt(viewport)
                return box if box and wide[0] - box[0] >= 48 else None

            pane["rules"] = desktop.wait(compact_prompt, "newly painted compact Rules search position")
        else:
            pane["rules"] = wide
        left, top, right, bottom = pane["rules"]
        point = (min(right - 4, left + 64), (top + bottom) // 2)
        desktop.click(point)
        result["inputs"].append({"click": rules_prompt, "xy": point})
        desktop.type_chars("maple")
        result["inputs"].append({"type": "maple", "target": "rules search"})
        return {**exact_draft(pane["rules"], "maple"), "input_strip": pane["rules"]}

    def protect_rules():
        shortcut("focused Rules search")
        desktop.visible((rules_heading,), (PALETTE_LABEL,))
        return exact_draft(pane["rules"], "maple")

    def continue_in_rules():
        # No click, windowfocus call, Tab, or keyboard clear between the
        # shortcut and this append. It must already be the same input.
        desktop.type_chars("fir")
        result["inputs"].append({"type_without_refocus": "fir", "target": "rules search"})
        desktop.visible((rules_heading,), (PALETTE_LABEL,))
        return exact_draft(pane["rules"], "maplefir")

    idle_seen = record("idle-title-bar-without-preview", idle)
    before = catalog_readback(home)

    def unchanged():
        after = catalog_readback(home)
        if not all(f"{name}.yaml" in before["documents"] for name in PROFILE_NAMES):
            raise NotObserved("both disposable fixture profiles must exist before testing")
        def digest(state):
            return hashlib.sha256(json.dumps(state, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        result["shortcut_catalog_readback"] = {"before_sha256": digest(before), "after_sha256": digest(after),
                                              "active_selection_present": before["selection"] is not None}
        if before != after:
            raise NotObserved("fixture profile files or active selection changed during local preview")

    if idle_seen and record("ctrl-k-opens-real-preview", open_preview):
        record("preview-accepts-typing-without-refocus", type_in_preview)
    if record("rules-search-has-keyboard-focus", focus_rules) and record("rules-ctrl-k-preserves-page-and-query", protect_rules):
        record("rules-search-keeps-focus-for-subsequent-typing", continue_in_rules)
    record("shortcut-preview-leaves-fixture-catalog-unchanged", unchanged)
    return result


def scenario(surface, viewport, desktop, home, workflow=WORKSPACE):
    if workflow == SLINT_PALETTE_SHORTCUT:
        if surface != "slint":
            raise ValueError("the native shortcut scenario is Slint only")
        return slint_palette_shortcut(viewport, desktop, home)
    result = {"surface": surface, "viewport": viewport, "checks": [], "inputs": []}
    focused_import = workflow == NSH_IMPORT

    def record(name, step):
        try:
            step()
        except NotObserved as error:
            result["checks"].append({"step": name, "status": "not-observed", "detail": str(error),
                                     "last_frame_sha256": desktop.last_frame_sha256,
                                     "last_body_dominant_color_fraction": desktop.last_business_body_dominant_fraction})
            return False
        result["checks"].append({"step": name, "status": "observed",
                                 "last_frame_sha256": desktop.last_frame_sha256})
        return True

    def click(label, region="body"):
        target, point = desktop.find(label, region)
        result["inputs"].append({"click": target, "xy": list(point)})
        desktop.click(point)

    def enter_settings():
        desktop.resize("standard")
        click(("Settings",), "nav")
        if viewport == "compact":
            desktop.resize("compact")
        if surface == "nsh":
            desktop.wait(lambda: find_at(desktop.see(), ("Workspace shortcuts", "Theme")),
                         "legacy Theme or current Workspace shortcuts in Settings body")
        else:
            desktop.visible(("Runtime monitoring", "Network"))

    def catalog_rows():
        words = desktop.see()
        if all(find_at(words, (name,)) for name in PROFILE_NAMES):
            result["profile_catalog_witness"] = "same-frame"
            return
        if viewport != "compact":
            desktop.visible(PROFILE_NAMES)
            result["profile_catalog_witness"] = "same-frame"
            return
        # A 480px-tall viewport may put the second local card below the
        # fold. Its real content must be observable via actual wheel input.
        desktop.visible(("Juniper",))
        width, height = native.VIEWPORTS[viewport]
        desktop.input("mousemove", "--window", desktop.window, str(width // 2), str(height * 4 // 5))
        try:
            desktop.input("click", "--repeat", "4", "5")
            result["inputs"].append({"wheel_down": 4})
            desktop.visible(("Redwood",))
        finally:
            desktop.input("click", "--repeat", "8", "4")
        desktop.visible(("Juniper",))
        result["profile_catalog_witness"] = "separate-frames-with-scroll"

    if not focused_import:
        # Navigation only: no settings row, system switch or update is activated.
        record("settings-navigation-and-body", enter_settings)

    def enter_profiles():
        desktop.resize("standard")
        click(PLANS[surface]["nav"], "nav")
        # Two owner-authored rows, not just a sidebar label or a window title.
        desktop.visible(PROFILE_NAMES)

    settings_input_count = len(result["inputs"])
    entered = record("profiles-navigation", enter_profiles)
    if viewport == "compact" and len(result["inputs"]) > settings_input_count:
        def compact():
            desktop.resize("compact")
            catalog_rows()
        entered = record("profiles-retained-after-resize", compact) and entered
    if not entered:
        return result

    def filter_catalog():
        # Finding a filter, restoring the list, and returning focus are distinct
        # facts. In particular, a keyboard-only clear does not prove button focus.
        before_filter = catalog_readback(home)
        search_point = None

        def filtering():
            nonlocal search_point
            label, search_point = desktop.find(("Search by profile name or type",
                                                "Search profile name or path", "Search profiles"))
            result["inputs"].append({"click": label, "xy": list(search_point)})
            desktop.click(search_point)
            desktop.text("redw")  # Partial prefix cannot be confused with the full rendered row.
            result["inputs"].append({"type": "redw"})
            desktop.visible(("Redwood",), ("Juniper",))

        if record("profile-filter", filtering):
            def unchanged():
                if catalog_readback(home) != before_filter:
                    raise NotObserved("filtering changed the durable catalog")

            def clear_with_button():
                click(("Clear search",))
                # On a compact frame do not scroll or focus anything before
                # the following keyboard-only focus witness.
                desktop.visible(PROFILE_NAMES if viewport == "standard" else ("Juniper",))

            if find_one(desktop.see(), ("Clear search",)) is not None:
                def clear_and_focus():
                    # Do not re-click or Tab into the field after Clear. Typing
                    # must already reach it; then clear a second time to restore.
                    desktop.type_chars("redw")
                    result["inputs"].append({"type_without_refocus": "redw"})
                    desktop.visible(("Redwood",), ("Juniper",))
                    clear_with_button()
                    catalog_rows()
                    unchanged()
                if record("profile-clear-button-readback", clear_with_button):
                    record("profile-clear-restores-keyboard-focus", clear_and_focus)
            else:
                def keyboard_clear():
                    desktop.click(search_point)
                    desktop.text("")
                    catalog_rows()
                    unchanged()
                record("profile-keyboard-clear-readback", keyboard_clear)
                result["checks"].append({"step": "profile-clear-restores-keyboard-focus",
                                         "status": "not-observed", "detail": "no clear button was observed"})

    if not focused_import:
        filter_catalog()

    def cancel():
        before = catalog_readback(home)
        if focused_import:
            if not before["selection"]:
                raise NotObserved("no active selection record to verify during import cancellation")
            if not all(f"{name}.yaml" in before["documents"] for name in PROFILE_NAMES):
                raise NotObserved("expected durable fixture profile files are missing")
        marker = PLANS[surface]["modal_marker"]
        desktop.visible(("Juniper",), (marker,))
        click(PLANS[surface]["add"])
        if surface == "nsh":
            def dialog_open():
                desktop.visible((PLANS[surface]["modal_action"], marker), region="nsh-dialog")
            if not record("import-dialog-open", dialog_open):
                raise NotObserved("the import dialog did not expose its channel and Cancel controls")

            # Whole-modal OCR may miss text behind a native GTK input border.
            # Locate the two distinct boxes from the real labels, not a table
            # of click coordinates for the standard and compact windows.
            fields = {}

            def locate_fields():
                name = desktop.field_box("Profile name")
                url = desktop.field_box("Subscription URL")
                if name[3] > url[1]:
                    raise NotObserved("name and URL input readback regions overlap")
                fields.update(name=name, url=url)

            if record("import-field-labels", locate_fields):
                name, url = fields["name"], fields["url"]

                def contains(box, text):
                    desktop.wait(lambda: text in desktop.field_text(box), f"native field displays {text}")

                def draft_is(box, text):
                    # A substring could accept BirchMaple after Tab wrote to
                    # both boxes. Ignore caret punctuation, not other letters.
                    desktop.wait(lambda: normalize(desktop.field_text(box)) == text,
                                 f"native field contains only the synthetic draft {text}")

                record("import-name-hint-readable", lambda: contains(name, "myproxy"))
                record("import-url-hint-readable", lambda: contains(url, "example.test"))

                def initial_focus():
                    desktop.type_chars("Cedar")
                    result["inputs"].append({"type_without_refocus": "Cedar"})
                    draft_is(name, "cedar")

                def click_and_tab():
                    point = name[0] + 55, (name[1] + name[3]) // 2
                    desktop.click(point)
                    result["inputs"].append({"click": "Profile name field", "xy": list(point)})
                    desktop.text("Birch")
                    draft_is(name, "birch")
                    desktop.input("key", "--clearmodifiers", "Tab")
                    result["inputs"].append({"key": "Tab", "type": "Maple"})
                    desktop.type_chars("Maple")  # Non-URL draft; the submit action is never used.
                    draft_is(url, "maple")
                    draft_is(name, "birch")
                    desktop.input("key", "--clearmodifiers", "shift+Tab")
                    result["inputs"].append({"key": "Shift+Tab", "type": "Willow"})
                    desktop.text("Willow")
                    draft_is(name, "willow")
                    draft_is(url, "maple")

                record("import-initial-keyboard-focus", initial_focus)
                record("import-click-tab-and-reverse-focus", click_and_tab)
            click((marker,), "nsh-dialog")
        else:
            desktop.visible((marker,))
            record("import-name-hint-readable", lambda: desktop.find(PLANS[surface]["form"]))
            desktop.input("key", "--clearmodifiers", "Escape")
            result["inputs"].append({"key": "Escape"})
        desktop.visible(("Juniper",), (marker,))
        catalog_rows()
        after = catalog_readback(home)
        if focused_import:
            def fingerprint(state):
                data = json.dumps(state, sort_keys=True, separators=(",", ":")).encode()
                return hashlib.sha256(data).hexdigest()
            result["import_cancel_readback"] = {
                "before_sha256": fingerprint(before),
                "after_sha256": fingerprint(after),
                "fixture_profiles_checked": all(f"{name}.yaml" in before["documents"] for name in PROFILE_NAMES),
                "active_selection_checked": before["selection"] is not None,
            }
        if before != after:
            raise NotObserved("durable catalog or active selection changed after cancel")
        result["cancel_checked_selection_record"] = before["selection"] is not None

    record("import-form-open-then-cancel", cancel)
    return result


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True, help="the exact checkout commit")
    parser.add_argument("--checkout", type=Path, default=ROOT,
                        help="clean checkout of the candidate; defaults to this repository")
    parser.add_argument("--out", type=Path, required=True, help="new local receipt directory")
    parser.add_argument("--mihomo", type=Path, required=True, help="already staged pinned executable")
    parser.add_argument("--surface", choices=(*SURFACE_PACKAGES, "both"))
    parser.add_argument("--scenario", choices=(WORKSPACE, NSH_IMPORT, SLINT_PALETTE_SHORTCUT), default=WORKSPACE,
                        help="workspace, NSH import/cancel, or Slint Ctrl+K and Rules focus at both widths")
    parser.add_argument("--observe-timeout", type=float, default=DEFAULT_OBSERVE_TIMEOUT,
                        metavar="SECONDS", help="limit per render/readback wait and capture or OCR subprocess (default: %(default)s)")
    for surface in SURFACE_PACKAGES:
        selected = parser.add_mutually_exclusive_group()
        selected.add_argument(f"--{surface}-binary", type=Path)
        selected.add_argument(f"--{surface}-build", type=Path)
    args = parser.parse_args(argv)
    if not 0 < args.observe_timeout <= 60:
        parser.error("--observe-timeout must be greater than 0 and at most 60 seconds")
    if args.scenario == NSH_IMPORT:
        if args.surface not in (None, "nsh") or args.slint_binary or args.slint_build:
            parser.error("--scenario nsh-import runs NSH only")
        args.surface = "nsh"
    elif args.scenario == SLINT_PALETTE_SHORTCUT:
        if args.surface not in (None, "slint") or args.nsh_binary or args.nsh_build:
            parser.error("--scenario slint-palette-shortcut runs Slint only")
        args.surface = "slint"
    else:
        args.surface = args.surface or "both"
    return args


def trials_pass(trials, workflow):
    if workflow == SLINT_PALETTE_SHORTCUT:
        if (len(trials) != len(native.VIEWPORTS)
                or {trial["viewport"] for trial in trials} != set(native.VIEWPORTS)):
            return False
        for trial in trials:
            checks = trial["checks"]
            if (trial["surface"] != "slint" or len(checks) != len(SLINT_SHORTCUT_CHECKS)
                    or {check["step"] for check in checks} != SLINT_SHORTCUT_CHECKS):
                return False
    return all(c["status"] == "observed" for trial in trials for c in trial["checks"])


def main(argv=None):
    args = parse_args(argv)
    if not sys.platform.startswith("linux"):
        print("native Linux interaction smoke: requires Linux kernel seccomp and loopback", file=sys.stderr)
        return 2
    args.out = args.out.resolve()
    root = args.checkout.resolve()
    kernel = args.mihomo.resolve()
    chosen = tuple(SURFACE_PACKAGES) if args.surface == "both" else (args.surface,)
    try:
        require_physical_loopback()
        asset = locked_asset(kernel, root)
        with tempfile.TemporaryDirectory(prefix="native-product-interactions-") as scratch:
            work = Path(scratch)
            driver = native.runtime_environment(work / "driver")
            tree = native.checked_sha(args.sha, driver, root)
            if not native.product_tree_clean(driver, root):
                raise ValueError("product source tree is dirty; use an exact candidate checkout")
            for tool in ("Xvfb", "xdotool", "tesseract", "import", "xauth", "xwininfo", "xprop", "cc"):
                if not shutil.which(tool, path=driver["PATH"]):
                    raise ValueError(f"required offline tool is missing: {tool}")
            # Verification of archived inputs also has no permission to fetch.
            os.environ["CARGO_NET_OFFLINE"] = "true"
            products = {
                surface: native.product_info(surface, getattr(args, f"{surface}_binary"),
                                             getattr(args, f"{surface}_build"), root)
                for surface in chosen
            }
            seal = native.load_seal()
            subprocess.run([sys.executable, "-I", "-c", native.SEAL_PROBE], env=driver,
                           preexec_fn=seal, check=True, timeout=8)
            args.out.mkdir(parents=True, mode=0o700, exist_ok=False)
            channel = work / "native_x11_channel.so"
            native.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(Path(__file__).with_name("native_x11_channel.c")), "-o", str(channel)],
                       driver, timeout=30)
            trials = []
            with native.private_xvfb(work, args.out, driver) as (xenv, port):
                for surface, product in products.items():
                    staged = stage_product(product, kernel, work / f"{surface}-bin", asset["sha256"])
                    for viewport in native.VIEWPORTS:
                        trial = f"{surface}-{viewport}"
                        case = args.out / trial
                        case.mkdir(mode=0o700)
                        try:
                            with native.native_product_window(
                                surface, staged, work / trial, case, xenv, port, channel, seal,
                                prepare=fixture,
                            ) as (process, window, env, _):
                                desktop = Desktop(process, window, xenv, args.observe_timeout)
                                trials.append(scenario(surface, viewport, desktop, Path(env["MIHOMO_HOME"]),
                                                       args.scenario))
                        except (OSError, ValueError, subprocess.SubprocessError) as error:
                            trials.append({"surface": surface, "viewport": viewport,
                                           "inputs": [], "checks": [{"step": "native-window",
                                               "status": "not-observed", "detail": str(error)}]})
            inputs_unchanged = all(native.product_build.digest(p["binary_path"]) == p["binary_sha256"]
                                   for p in products.values())
            if (native.checked_sha(args.sha, driver, root) != tree
                    or not native.product_tree_clean(driver, root) or not inputs_unchanged):
                raise ValueError("source or executable changed during the run")
            verified = trials_pass(trials, args.scenario)
            recipe = (Path(__file__), Path(native.__file__), Path(__file__).with_name("native_x11_channel.c"))
            payload = {
                "kind": "native-linux-desktop-interaction-smoke",
                "certifies_parity": False,
                "scenario": args.scenario,
                "observe_timeout_seconds": args.observe_timeout,
                "sha": args.sha,
                "tree": tree,
                "utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
                "scope": "XTEST input, OCR readback, disposable local profile catalog; no Core start",
                "mihomo": asset,
                "viewport_sizes": native.VIEWPORTS,
                "fixture_sha256": {
                    "settings": hashlib.sha256(native.SETTINGS).hexdigest(),
                    "profile": hashlib.sha256(SAFE_PROFILE).hexdigest(),
                },
                "tool_sha256": {p.name: native.product_build.digest(p) for p in recipe},
                "products": {
                    s: {k: v for k, v in p.items() if not isinstance(v, Path)}
                    for s, p in products.items()
                },
                "observations": trials,
                "success": verified,
            }
            if args.scenario == SLINT_PALETTE_SHORTCUT:
                payload["scope"] = ("Native Slint Ctrl+K preview and Rules search focus; only local fixture drafts, "
                                    "no Confirm, Refresh, or Core start")
            destination = args.out / "interactions.json"
            destination.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
            print(f"{len(trials)} native product/viewport cells: {destination} (not parity certification)")
            return 0 if verified else 1
    except (KeyError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"native Linux interaction smoke: refused: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
