"""Pure negative controls; do not start or drive an application."""

import hashlib
import io
from pathlib import Path
import tempfile
import unittest
from PIL import Image

import native_nsh_proxies_keyboard_smoke as replay


EXACT = "\n".join((replay.HEADER, "read 0", replay.TRANSITIONS[0], "read 1",
                   replay.TRANSITIONS[1], "read 2", replay.TRANSITIONS[2], "read 3", ""))
DIGEST = "a" * 64


def complete_cell():
    return {"viewport": "compact", "geometry": [720, 480], "audit": replay.parse_audit(EXACT),
            "checks": [{"step": step, "status": "observed", "frame_sha256": DIGEST}
                       for step in sorted(replay.NEEDED)]}


class NativeProxyKeyboardEvidenceTests(unittest.TestCase):
    def test_every_commit_must_have_an_owner_read_and_no_rejected_attempt(self):
        self.assertTrue(replay.phase_observed(replay.parse_audit(EXACT), 3))
        self.assertFalse(replay.phase_observed(replay.parse_audit(EXACT + "reject\n"), 3))
        self.assertFalse(replay.phase_observed(replay.parse_audit(EXACT.removesuffix("read 3\n")), 3))
        for invalid in (
            EXACT.removesuffix("\n"),
            EXACT.replace("read 1\n", ""),
            EXACT.replace("pin birch 11 12", "pin alder 11 12"),
            EXACT.replace(replay.HEADER, "wrong example"),
            EXACT + replay.TRANSITIONS[0] + "\n",
        ):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                replay.parse_audit(invalid)

    def test_requires_one_actual_frame_per_visual_check_and_each_requested_viewport(self):
        cell = complete_cell()
        self.assertTrue(replay.passed([cell], ("compact",)))
        self.assertFalse(replay.passed([cell], ("compact", "standard")))
        self.assertFalse(replay.passed([cell, cell], ("compact",)))
        cell["geometry"] = [1180, 780]
        self.assertFalse(replay.passed([cell], ("compact",)))
        cell = complete_cell()
        next(step for step in cell["checks"] if step["step"] == "same-enter-closes-local-details")[
            "frame_sha256"] = None
        self.assertFalse(replay.passed([cell], ("compact",)))
        cell = complete_cell()
        cell.pop("audit")
        self.assertFalse(replay.passed([cell], ("compact",)))

    def test_detail_does_not_require_the_clipped_neighbor_but_must_belong_to_birch(self):
        def line(y, x, text):
            words = []
            for token in text.split():
                words.append(replay.interaction.Word(token, ("1", str(y), "1"), x, y,
                                                     len(token) * 7, 10))
                x += len(token) * 7 + 5
            return words
        member = line(105, 93, "Birch fixture")
        button = line(101, 337, "Collapse")
        label = line(144, 93, "Protocol")
        value = line(168, 93, "Not observed")
        words = member + button + label + value
        self.assertIsNone(replay.visible_member_rows(words, 48))
        self.assertEqual(replay.detail_readback(words, True)["first_value_y"], 173)
        self.assertIsNone(replay.detail_readback(member + button, True))
        self.assertIsNone(replay.detail_readback(member + button + label, True))
        self.assertIsNone(replay.detail_readback(words + line(125, 93, "Alder fixture"), True))
        self.assertIsNone(replay.detail_readback(member + button + line(144, 390, "Protocol") + value, True))
        self.assertIsNone(replay.detail_readback(line(105, 48, "Selected: Birch fixture") + button + label + value, True))
        closed = member + line(101, 337, "Expand")
        self.assertEqual(replay.detail_readback(closed, False)["disclosure"], "Expand")
        self.assertIsNone(replay.detail_readback(closed + button, False))
        self.assertIsNone(replay.detail_readback(closed + label, False))

    def test_selected_button_color_is_not_ocr_ink(self):
        image = Image.new("RGB", (4, 1))
        image.putdata([(27, 144, 250), (36, 36, 36), (235, 240, 250), (165, 174, 190)])
        with Image.open(io.BytesIO(replay.dark_body_ocr(image, (0, 0, 4, 1), 1))) as prepared:
            white_ink, soft_ink = prepared.getpixel((2, 0)), prepared.getpixel((3, 0))
            self.assertEqual(prepared.getpixel((0, 0)), 255)
            self.assertEqual(prepared.getpixel((1, 0)), 255)
            self.assertEqual(white_ink, 0)
            self.assertLess(soft_ink, 60)

    def test_renamed_wrong_bytes_rejected_before_any_process(self):
        def digest(path):
            return hashlib.sha256(path.read_bytes()).hexdigest()

        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / replay.EXAMPLE
            binary.write_bytes(b"\x7fELF without the fixture markers")
            with self.assertRaisesRegex(ValueError, "fixture markers"):
                replay.verify_fixture_bytes(binary, digest(binary), digest)
            # Pure signature-gate input, never an executable.
            binary.write_bytes(b"\x7fELF" + b"\x00".join(replay.FIXTURE_TAGS))
            replay.verify_fixture_bytes(binary, digest(binary), digest)
            with self.assertRaises(ValueError):
                replay.verify_fixture_bytes(binary, "b" * 64, digest)


if __name__ == "__main__":
    unittest.main()
