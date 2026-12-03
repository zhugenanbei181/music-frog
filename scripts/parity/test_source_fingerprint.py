"""The legacy repository snapshot is audit provenance, never an acceptance freshness gate.

The published receipt lives outside the scanned source tree, so republishing a
corpus never changes the fingerprint of the source it attests.
"""
from pathlib import Path
import subprocess
import tempfile
import unittest

from visual_receipts import source_fingerprint


class CaptureSourceTests(unittest.TestCase):
    def test_source_changes_count_but_published_capture_receipts_do_not(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(['git','init','--quiet',str(root)], check=True)
            icon = root / 'crates/widgets/assets/icon.png'
            icon.parent.mkdir(parents=True)
            icon.write_bytes(b'original icon')
            matrix = root / 'scripts/scenarios.tsv'
            matrix.parent.mkdir(parents=True)
            matrix.write_text('first scene\n')
            receipt = root / '.evidence/corpora/widgets/manifest.tsv'
            receipt.parent.mkdir(parents=True)
            receipt.write_text('first process receipt\n')
            initial = source_fingerprint(root)
            receipt.write_text('different process receipt\n')
            self.assertEqual(initial, source_fingerprint(root))
            icon.write_bytes(b'changed runtime icon')
            changed = source_fingerprint(root)
            self.assertNotEqual(initial, changed)
            matrix.write_text('different scene\n')
            self.assertNotEqual(changed, source_fingerprint(root))

    def test_registry_conclusions_do_not_move_but_registry_inputs_do(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(['git','init','--quiet',str(root)], check=True)
            evidence = root / 'scripts/parity/feature_evidence.tsv'
            evidence.parent.mkdir(parents=True)
            evidence.write_text(
                'feature_id\tsurface\tlevel\tstatus\ttest_id\tpaths\treason\n'
                'rollback\ticed\tscenario\tanchored\tcrate::test\tsuccess\tshort reason\n'
            )
            initial = source_fingerprint(root)
            evidence.write_text(
                'feature_id\tsurface\tlevel\tstatus\ttest_id\tpaths\treason\n'
                'rollback\ticed\tscenario\tanchored\tcrate::test\tsuccess\ta much longer reason\n'
            )
            self.assertEqual(initial, source_fingerprint(root),
                             'a refreshed conclusion must not look like a product edit')
            evidence.write_text(
                'feature_id\tsurface\tlevel\tstatus\ttest_id\tpaths\treason\n'
                'rollback\ticed\tscenario\tanchored\tcrate::different_test\tsuccess\ta much longer reason\n'
            )
            self.assertNotEqual(initial, source_fingerprint(root),
                                'a changed anchor test must still move the fingerprint')
