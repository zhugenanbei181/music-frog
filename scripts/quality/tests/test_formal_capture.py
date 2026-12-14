"""Synthetic one-pixel batches; never read or write the actual local corpus."""
import contextlib
import hashlib
import io
import os
from pathlib import Path
from types import SimpleNamespace
import struct
import sys
import tempfile
import time
import unittest
from unittest.mock import patch
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_formal_capture as audit


def pixel(c):
    def chunk(key, data):
        return struct.pack(">I", len(data)) + key + data + struct.pack(">I", zlib.crc32(key + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes([0, c, 0, 0]))) + chunk(b"IEND", b""))


def save(path, data):
    path.parent.mkdir(exist_ok=True, parents=True)
    path.write_bytes(data if isinstance(data, bytes) else data.encode())


class FormalBatchTest(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()
        self.batch = self.root / "candidate-run"
        integrity = audit.guard("capture-corpus-integrity-guard.py")
        identity = audit.guard("screenshot-identity-guard.py")
        import visual_receipts

        def replace(mock):
            mock.start()
            self.addCleanup(mock.stop)

        captures = self.root / ".evidence/captures"
        replace(patch.object(audit, "ROOT", self.root))
        replace(patch.object(audit, "CAPTURES", captures))
        guards = {"capture-corpus-integrity-guard.py": integrity, "screenshot-identity-guard.py": identity,
                  "receipt-freshness-guard.py": SimpleNamespace(latest_run=lambda root: self.latest),
                  "slint-dock-material-guard.py": SimpleNamespace(find_latest_published_run=lambda run: run)}
        replace(patch.object(audit, "guard", side_effect=guards.__getitem__))
        replace(patch.object(audit, "git", return_value="a" * 12))
        replace(patch.object(visual_receipts, "source_fingerprint", return_value="fixture"))
        replace(patch.dict(os.environ, CARGO_NET_OFFLINE="true"))
        replace(patch.object(sys, "argv", ["check", str(self.batch)]))
        save(captures / "formal.begin", "a" * 12 + "\n")
        self.alias = self.root / identity.ALIAS_MANIFEST
        self.digest = hashlib.sha256(pixel(1)).hexdigest()
        save(self.alias, "\t".join(identity.ALIAS_FIELDS) + "\nslint\t.evidence/corpora/slint/two.png\t"
             + self.digest + "\t.evidence/corpora/slint/one.png\tfixture\n")
        for number, surface in enumerate(integrity.SURFACES, 1):
            time.sleep(.01)
            name = surface.name
            run = captures / name / "20261214T010000Z_aaaaaaaaaaaa_clean_123"
            if number == 1:
                self.latest = run
            out = self.root / surface.out_dir
            keys = ["one", "two"] if number == 1 else ["one"]
            data = pixel(number)
            digest = hashlib.sha256(data).hexdigest()
            matrix = self.root / surface.matrix
            extra = "locale" if number == 1 else "shape"
            text = f"name\tpage\tskin\twindow_size\t{extra}\n"
            index = "\t".join(integrity.MANIFEST_FIELDS) + ("\tlocale" if number == 1 else "") + "\n"
            for key in keys:
                text += key + "\tpage\tdark\t1x1\t" + ("zh-CN" if number == 1 else "shape") + "\n"
                index += key + "\t" + ("page" if number == 1 else "shape")
                index += f"\tdark\t1x1\t100\t5\t1\t1\t{len(data)}\t{digest}\tok"
                index += ("\tzh-CN" if number == 1 else "") + "\n"
                save(out / (key + ".png"), data)
                save(run / key / "image.png", data)
            save(matrix, text)
            save(self.batch / "candidate" / surface.matrix, text)
            save(self.batch / name / "formal-run", str(run.relative_to(self.root)))
            save(out / "manifest.tsv", index)
            save(run / "capture-manifest.tsv", index)
            archive = Path(".evidence/builds") / ("b" * 64)
            save(self.root / archive / "build.json", "fixture")
            save(run / "product-build.json", "fixture")
            meta = dict(run_id=run.name, git_head="a" * 12, matrix=matrix, scenario_count=len(keys),
                        source_fingerprint="fixture", command=f"bash scripts/capture-{name}-matrix.sh",
                        build_manifest=archive / "build.json", binary=archive / "binary")
            save(run / "capture-metadata.txt", "".join(f"{k}={v}\n" for k, v in meta.items()))
        self.out, self.run = out, run

        def run_identity(root, run, surface):
            lines = (run / "capture-metadata.txt").read_text().splitlines()
            meta = dict(line.split("=", 1) for line in lines)
            return meta, dict(build_id="b" * 64, binary=meta["binary"])

        replace(patch.object(visual_receipts, "run_identity", side_effect=run_identity))

    def check(self, code, expected=""):
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            result = audit.main()
        self.assertEqual((result, output.getvalue()), (code, expected))

    def test_exact_and_stale(self):
        self.check(0)
        changed = self.alias.read_text().replace(self.digest, "0" * 64)
        save(self.alias, changed)
        self.check(1, f"alias_record=1 sha256={self.digest}\n")
        self.assertEqual(self.alias.read_text(), changed)

    def test_freshness_must_select_the_formal_batch(self):
        self.latest = self.run
        self.check(2)

    def test_extra_pixels_and_corruption(self):
        save(self.out / "nested/private.png", pixel(4))
        self.check(2)
        (self.out / "nested/private.png").unlink()
        save(self.out / "one.png", pixel(4))
        self.check(2)

    def test_mixed_batches_and_diagnostics(self):
        save(self.run / "scenarios-selected.tsv", "untrusted")
        self.check(2)
        (self.run / "scenarios-selected.tsv").unlink()
        metadata = self.run / "capture-metadata.txt"
        save(metadata, metadata.read_text().replace("fixture", "untrusted"))
        self.check(2)

    def test_wrong_shape_even_in_matching_manifests(self):
        for path in [self.out / "manifest.tsv", self.run / "capture-manifest.tsv"]:
            save(path, path.read_text().replace("shape", "page"))
        self.check(2)
