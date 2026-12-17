from contextlib import redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import native_interaction_smoke as interactions


class InteractionToolTests(unittest.TestCase):
    def test_ocr_clicks_from_same_line_at_original_coordinates(self):
        header = "level\tblock_num\tpar_num\tline_num\tleft\ttop\twidth\theight\tconf\ttext\n"
        reply = header + "\n".join([
            "5\t1\t1\t1\t4\t6\t30\t18\t95\tAdd",
            "5\t1\t1\t1\t40\t6\t44\t18\t93\tprofile",
            "5\t1\t1\t2\t4\t90\t44\t18\t91\tSearch",
            "5\t1\t1\t3\t4\t130\t40\t18\t91\tProfiles",
            "5\t2\t1\t1\t30\t8\t40\t18\t19\tBogus",
        ])
        words = interactions.read_words(reply, offset=(120, 10))
        self.assertEqual(interactions.find_one(words, ("Add profile",)), ("Add profile", (142, 17)))
        self.assertIsNone(interactions.find_one(words, ("Search Profiles", "Bogus")))
        self.assertIsNone(interactions.find_one(words + words, ("Add profile",)))

    def test_tesseract_quote_does_not_swallow_next_control_and_scale_matches(self):
        raw = (
            'level\tblock_num\tpar_num\tline_num\tleft\ttop\twidth\theight\tconf\ttext\n'
            '5\t1\t1\t1\t3\t6\t9\t12\t91\t"Import\n'
            '5\t2\t1\t1\t15\t18\t21\t24\t92\tCancel\n'
        )
        words = interactions.read_words(raw, offset=(8, 4), scale=3)
        self.assertEqual(interactions.find_one(words, ("Cancel",)), ("Cancel", (16, 14)))

    def test_ocr_uses_the_observation_limit_and_reports_its_own_timeout(self):
        environment = {"PATH": "/fixture"}
        with patch.object(interactions.Desktop, "focus"):
            desktop = interactions.Desktop(None, "unused-window", environment, observe_timeout=12)
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0, b"word")) as run:
            self.assertEqual(desktop.recognize(b"frame", "7"), "word")
        self.assertEqual(run.call_args.kwargs["timeout"], 12)
        self.assertEqual(run.call_args.kwargs["env"]["OMP_THREAD_LIMIT"], "1")
        self.assertNotIn("OMP_THREAD_LIMIT", environment)
        with patch.object(subprocess, "run", side_effect=subprocess.TimeoutExpired("tesseract", 12)):
            with self.assertRaisesRegex(interactions.NotObserved, "Tesseract readback timed out after 12s"):
                desktop.recognize(b"frame", "11", "tsv")

    def test_egress_guard_refuses_nonloopback_routes(self):
        for route, contents in (
                ("/proc/net/route", "Iface\tDestination\neth0\t00000000\n"),
                ("/proc/net/ipv6_route", "000000 00 0000 enp0s3\n"),
        ):
            with self.subTest(route=route), patch.object(interactions.native, "require_loopback_namespace"), patch.object(
                Path, "read_text", autospec=True, side_effect=lambda p: contents if str(p) == route else "",
            ):
                with self.assertRaisesRegex(ValueError, "routes confined"):
                    interactions.require_physical_loopback()

    def test_version_gate_rejects_other_calls_and_uses_verified_bytes(self):
        with tempfile.TemporaryDirectory() as temp:
            work = Path(temp)
            binary = work / "infiltrator-nsh"
            binary.write_bytes(b"fixture product")
            kernel = work / "verified-origin"
            kernel.write_text("#!/bin/sh\nprintf '%s' \"$*\"\n")
            digest = interactions.native.product_build.digest
            lock = work / "packaging"
            lock.mkdir()
            (lock / "mihomo-assets.json").write_text(json.dumps({
                "version": "v1.2.3",
                "assets": [{"target": "x86_64-unknown-linux-gnu", "binary_sha256": digest(kernel)}],
            }))
            with patch.object(interactions.platform, "machine", return_value="x86_64"):
                asset = interactions.locked_asset(kernel, work)
                with self.assertRaisesRegex(ValueError, "not .*locked"):
                    interactions.locked_asset(binary, work)
            product = {"binary_path": binary, "binary_sha256": digest(binary)}
            staged = interactions.stage_product(product, kernel, work / "staged", asset["sha256"])
            gate = staged["binary_path"].with_name("mihomo")
            accepted = subprocess.run([str(gate), "-v"], capture_output=True, check=True)
            self.assertEqual(accepted.stdout, b"-v")
            for args in ([], ["-d", "/never"], ["-v", "-d", "/never"]):
                denied = subprocess.run([str(gate), *args], capture_output=True, check=False)
                self.assertEqual(denied.returncode, 64)
                self.assertEqual(denied.stdout, b"")
            with self.assertRaisesRegex(ValueError, "Mihomo changed"):
                interactions.stage_product(product, kernel, work / "bad-binary", "0" * 64)


class ImportProbeDesktop:
    """One fake transport for deterministic harness tests, never a native receipt."""

    name = (100, 130, 330, 150)
    url = (100, 210, 330, 230)
    controls = {"Profiles": (90, 15), "Import from URL file or clipboard": (170, 40),
                "Cancel": (270, 310), "name": (155, 140)}
    last_frame_sha256 = "0" * 64
    last_business_body_dominant_fraction = None

    def __init__(self, broken_key=None, on_cancel=lambda: None, mirror_forward=False):
        self.broken_key, self.on_cancel = broken_key, on_cancel
        self.mirror_forward = mirror_forward
        self.catalog_open = self.modal_open = False
        self.focused = None
        self.drafts = {"name": "", "url": ""}
        self.events = []

    def resize(self, viewport):
        self.events.append(("resize", viewport))

    def find(self, labels, region="body"):
        label, = labels
        return label, self.controls[label]

    def click(self, point):
        label, = (name for name, xy in self.controls.items() if xy == point)
        self.events.append(("click", label))
        if label == "Profiles":
            self.catalog_open = True
        elif label == "Import from URL file or clipboard":
            assert self.catalog_open
            self.modal_open, self.focused = True, "name"
        elif label == "Cancel":
            assert self.modal_open
            self.modal_open, self.focused = False, None
            self.on_cancel()
        elif label == "name":
            self.focused = "name"

    def see(self):
        return [interactions.Word(label, ("1", "1", str(i)), 30, 30 * i, 20, 10)
                for i, label in enumerate(interactions.PROFILE_NAMES, 1)]

    def visible(self, present, absent=(), region="body"):
        assert self.catalog_open
        current = {"Import from file", "Cancel"} if self.modal_open else set(interactions.PROFILE_NAMES)
        if not set(present) <= current or set(absent) & current:
            raise interactions.NotObserved("unexpected fixture screen")

    def field_box(self, label):
        assert self.modal_open
        return {"Profile name": self.name, "Subscription URL": self.url}[label]

    def field_text(self, box):
        role = {self.name: "name", self.url: "url"}[box]
        fallback = {"name": "profile name (e.g. myproxy)", "url": "https://example.test/profile.yaml"}
        return self.drafts[role].casefold() or fallback[role]

    def input(self, *args):
        assert args[:2] == ("key", "--clearmodifiers")
        key = args[2]
        self.events.append(("key", key))
        if self.broken_key != key:
            self.focused = {"Tab": "url", "shift+Tab": "name"}[key]

    def type_chars(self, text):
        self.events.append(("type", text))
        self.drafts[self.focused] += text
        if self.mirror_forward and self.focused == "url":
            self.drafts["name"] += text

    def text(self, text):
        self.events.append(("replace", text))
        self.drafts[self.focused] = text

    @staticmethod
    def wait(check, description):
        if not (value := check()):
            raise interactions.NotObserved(description)
        return value


class FocusedImportTests(unittest.TestCase):
    def replay(self, viewport="standard", broken_key=None, mutate=None, with_selection=True, mirror_forward=False):
        with tempfile.TemporaryDirectory() as scratch:
            home = Path(scratch)
            interactions.fixture({"MIHOMO_HOME": str(home)})
            reference = home / "configs/active-profile-reference.json"
            if with_selection:
                reference.write_text(json.dumps({"selection": {"profile_id": "fixture-default"}}))

            def on_cancel():
                if mutate == "selection":
                    reference.write_text(json.dumps({"selection": {"profile_id": "unexpected"}}))
                elif mutate == "file":
                    (home / "configs/engines/mihomo/Juniper.yaml").write_text("unexpected change")

            desktop = ImportProbeDesktop(broken_key=broken_key, on_cancel=on_cancel, mirror_forward=mirror_forward)
            result = interactions.scenario("nsh", viewport, desktop, home, interactions.NSH_IMPORT)
        self.assertFalse(desktop.modal_open)
        return result, desktop.events

    def test_focused_mode_only_runs_import_at_both_sizes(self):
        for viewport in ("standard", "compact"):
            with self.subTest(viewport=viewport):
                result, events = self.replay(viewport)
                self.assertNotIn(("click", "Settings"), events)
                self.assertNotIn(("type", "redw"), events)
                self.assertEqual(events[events.index(("key", "Tab")) + 1], ("type", "Maple"))
                self.assertEqual(events[events.index(("key", "shift+Tab")) + 1], ("replace", "Willow"))
                self.assertEqual(events[-1], ("click", "Cancel"))
                self.assertEqual({check["status"] for check in result["checks"]}, {"observed"})
                readback = result["import_cancel_readback"]
                self.assertTrue(readback["active_selection_checked"])
                self.assertTrue(readback["fixture_profiles_checked"])
                self.assertEqual(readback["before_sha256"], readback["after_sha256"])

    def test_a_tab_that_does_not_change_focused_field_is_not_observed(self):
        for key in ("Tab", "shift+Tab"):
            with self.subTest(key=key):
                result, events = self.replay(broken_key=key)
                self.assertEqual(events[-1], ("click", "Cancel"))
                checks = {item["step"]: item["status"] for item in result["checks"]}
                self.assertEqual(checks["import-click-tab-and-reverse-focus"], "not-observed")
                self.assertEqual(checks["import-form-open-then-cancel"], "observed")

    def test_typing_into_both_fields_does_not_fake_a_correct_tab(self):
        result, events = self.replay(mirror_forward=True)
        checks = {item["step"]: item["status"] for item in result["checks"]}
        self.assertEqual(checks["import-click-tab-and-reverse-focus"], "not-observed")
        self.assertEqual(events[-1], ("click", "Cancel"))

    def test_missing_selection_or_cancel_that_mutates_durable_state_cannot_pass(self):
        result, events = self.replay(with_selection=False)
        self.assertNotIn(("click", "Import from URL file or clipboard"), events)
        self.assertEqual(result["checks"][-1]["status"], "not-observed")
        for change in ("file", "selection"):
            with self.subTest(change=change):
                result, events = self.replay(mutate=change)
                self.assertEqual(events[-1], ("click", "Cancel"))
                self.assertEqual(result["checks"][-1]["status"], "not-observed")
                readback = result["import_cancel_readback"]
                self.assertNotEqual(readback["before_sha256"], readback["after_sha256"])

    def test_cli_selects_nsh_only_without_changing_default_scope(self):
        base = ["--sha", "0" * 40, "--out", "result", "--mihomo", "verified-kernel"]
        self.assertEqual(interactions.parse_args(base).surface, "both")
        focused = base + ["--scenario", "nsh-import"]
        args = interactions.parse_args(focused + ["--observe-timeout", "12"])
        self.assertEqual((args.surface, args.observe_timeout), ("nsh", 12))
        for forbidden in (["--surface", "slint"], ["--surface", "both"], ["--slint-binary", "other"],
                          ["--observe-timeout", "0"], ["--observe-timeout", "nan"]):
            with self.subTest(forbidden=forbidden), redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as error:
                    interactions.parse_args(focused + forbidden)
                self.assertEqual(error.exception.code, 2)


class PaletteProbeDesktop:
    """Strict synthetic input transport only; it cannot produce a native receipt."""

    last_frame_sha256 = "0" * 64
    chrome = (30, 22)
    rules = (57, 235)

    def __init__(self, lose_palette_focus=False, steal_rules_focus=False, on_preview=lambda: None,
                 stale_compact_frames=0):
        self.lose_palette_focus = lose_palette_focus
        self.steal_rules_focus = steal_rules_focus
        self.on_preview = on_preview
        self.page = "home"
        self.viewport = "standard"
        self.focus = None
        self.value = ""
        self.events = []
        self.stale_compact_frames = stale_compact_frames
        self.compact_rules_paints = []

    @property
    def last_frame_size(self):
        return interactions.native.VIEWPORTS[self.viewport]

    def resize(self, viewport):
        self.viewport = viewport
        self.events.append(("resize", viewport))

    def find(self, labels, region):
        control = {("chrome", "Lumen"): self.chrome, ("nav", "Rules"): self.rules}
        return labels[0], control[(region, labels[0])]

    def click(self, point):
        self.events.append(("click", point))
        if point == self.rules:
            self.page, self.focus, self.value = "rules", None, ""
        elif point != self.chrome:
            assert self.page == "rules"
            self.focus = "rules"

    def input(self, *args):
        assert args == ("key", "--clearmodifiers", "ctrl+k")
        self.events.append(("key", "ctrl+k"))
        if self.page == "home":
            self.page, self.focus = "palette", None if self.lose_palette_focus else "palette"
            self.on_preview()
        elif self.page == "rules" and self.steal_rules_focus:
            self.page, self.focus = "palette", "palette"

    def type_chars(self, value):
        self.events.append(("type", value))
        if self.focus is not None:
            self.value += value

    def see(self):
        values = {"home": ["Overview" if self.viewport == "standard" else "Dashboard",
                           "Egress IP has not been observed", "default"],
                  "palette": ["Shell", interactions.PALETTE_LABEL, interactions.PALETTE_LABEL, "Total 27 quick commands"],
                  "rules": ["Runtime rules", "Search rules"]}[self.page]
        x = 180
        if self.page == "rules" and self.viewport == "compact":
            if self.stale_compact_frames:
                self.stale_compact_frames -= 1
            else:
                x = 100
            self.compact_rules_paints.append(x)
        words = []
        for i, line in enumerate(values):
            words.extend(interactions.Word(text, ("1", "1", str(i)), x + 40 * j, 100 + 42 * i, 31, 10)
                         for j, text in enumerate(line.split()))
        return words

    def visible(self, present, absent=()):
        words = self.see()
        if any(not interactions.find_at(words, (label,)) for label in present) or interactions.find_at(words, absent):
            raise interactions.NotObserved("unexpected observed fixture route")

    def field_text(self, box):
        return self.value

    @staticmethod
    def wait(check, description):
        for _ in range(3):
            if value := check():
                return value
        raise interactions.NotObserved(description)


class SlintPaletteShortcutTests(unittest.TestCase):
    def replay(self, viewport="standard", lose_palette_focus=False, steal_rules_focus=False, mutate=False,
               stale_compact_frames=0):
        with tempfile.TemporaryDirectory() as scratch:
            home = Path(scratch)
            interactions.fixture({"MIHOMO_HOME": str(home)})

            def changed():
                if mutate:
                    (home / "configs/engines/mihomo/Juniper.yaml").write_text("unexpected write")

            desktop = PaletteProbeDesktop(lose_palette_focus, steal_rules_focus, changed, stale_compact_frames)
            result = interactions.scenario("slint", viewport, desktop, home, interactions.SLINT_PALETTE_SHORTCUT)
        return result, desktop.events

    def test_only_ctrl_k_and_direct_typing_without_confirm_at_both_sizes(self):
        cells = []
        for viewport in ("standard", "compact"):
            result, events = self.replay(viewport)
            self.assertEqual({check["status"] for check in result["checks"]}, {"observed"})
            keys = [event for event in events if event[0] == "key"]
            self.assertEqual(keys, [("key", "ctrl+k"), ("key", "ctrl+k")])
            self.assertEqual(events[events.index(keys[0]) + 1], ("type", "cedar"))
            self.assertEqual(events[-2:], [("key", "ctrl+k"), ("type", "fir")])
            self.assertEqual(events[0], ("resize", viewport))
            self.assertEqual(result["shortcut_catalog_readback"]["before_sha256"],
                             result["shortcut_catalog_readback"]["after_sha256"])
            cells.append(result)
        self.assertTrue(interactions.trials_pass(cells, interactions.SLINT_PALETTE_SHORTCUT))
        self.assertFalse(interactions.trials_pass(cells[:1], interactions.SLINT_PALETTE_SHORTCUT))

    def test_preview_without_focus_and_shortcut_stealing_a_real_draft_fail(self):
        for args, step in (({"lose_palette_focus": True}, "preview-accepts-typing-without-refocus"),
                           ({"steal_rules_focus": True}, "rules-ctrl-k-preserves-page-and-query"),
                           ({"mutate": True}, "shortcut-preview-leaves-fixture-catalog-unchanged")):
            with self.subTest(args=args):
                cell, _ = self.replay(**args)
                outcomes = {check["step"]: check["status"] for check in cell["checks"]}
                self.assertEqual(outcomes[step], "not-observed")

    def test_old_rules_paint_cannot_be_used_after_the_window_resizes(self):
        cell, events = self.replay(viewport="compact", stale_compact_frames=1)
        first_focus = next(c for c in cell["checks"] if c["step"] == "rules-search-has-keyboard-focus")
        self.assertEqual(first_focus["status"], "observed")
        self.assertEqual(first_focus["input_strip"][0], 96)
        self.assertIn(("click", (160, 147)), events)
        self.assertNotIn(("click", (240, 147)), events)

        cell, events = self.replay(viewport="compact", stale_compact_frames=3)
        first_focus = next(c for c in cell["checks"] if c["step"] == "rules-search-has-keyboard-focus")
        self.assertEqual(first_focus["status"], "not-observed")
        self.assertNotIn(("type", "maple"), events)

    def test_one_palette_label_does_not_prove_both_controls(self):
        desktop = PaletteProbeDesktop()
        desktop.page = "palette"
        words = desktop.see()
        self.assertIsNotNone(interactions.slint_palette_prompt(words))
        heading_only = words[:1] + words[4:]
        self.assertIsNone(interactions.slint_palette_prompt(heading_only))
        self.assertIsNone(interactions.slint_palette_prompt(heading_only, lambda box: "not the input"))
        seen = []

        def physical_prompt(box):
            seen.append(box)
            return interactions.PALETTE_LABEL

        strip = interactions.slint_palette_prompt(heading_only, physical_prompt)
        self.assertEqual(seen, [strip])
        self.assertLess(strip[3], heading_only[1].y)
        self.assertIsNone(interactions.slint_palette_prompt(heading_only[:4], physical_prompt))
        self.assertEqual(seen, [strip])

    def test_the_shortcut_cli_uses_only_slint(self):
        args = ["--sha", "0" * 40, "--out", "result", "--mihomo", "verified-kernel",
                "--scenario", interactions.SLINT_PALETTE_SHORTCUT]
        self.assertEqual(interactions.parse_args(args).surface, "slint")
        for forbidden in (["--surface", "nsh"], ["--surface", "both"], ["--nsh-binary", "nsh"]):
            with self.subTest(forbidden=forbidden), redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as error:
                    interactions.parse_args(args + forbidden)
                self.assertEqual(error.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
