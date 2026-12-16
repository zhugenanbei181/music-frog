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


if __name__ == "__main__":
    unittest.main()
