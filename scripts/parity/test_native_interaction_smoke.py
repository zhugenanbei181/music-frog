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


if __name__ == "__main__":
    unittest.main()
