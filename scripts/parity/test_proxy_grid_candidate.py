"""Exercise the staging request and the exact Bash child environment, not UI geometry."""
import csv
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stage_proxy_layout_matrix as plan


class Candidate(unittest.TestCase):
    def test_append_only_unique_and_never_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "candidate"
            seed = Path(tmp) / "before"
            for rel in plan.CANONICAL_MATRIX.values():
                rows = (plan.ROOT / rel).read_bytes().splitlines(keepends=True)
                self.assertTrue(rows[-1].startswith((plan.CANDIDATE + "\t").encode()))
                (seed / rel).parent.mkdir(parents=True, exist_ok=True)
                (seed / rel).write_bytes(b"".join(rows[:-1]))
            plan.candidate(target, seed)
            for rel in plan.CANONICAL_MATRIX.values():
                baseline = (seed / rel).read_bytes()
                data = (target / rel).read_bytes()
                self.assertEqual(data, (plan.ROOT / rel).read_bytes())
                self.assertTrue(data.startswith(baseline))
                self.assertEqual(len(data.splitlines()), len(baseline.splitlines()) + 1)
                row = list(csv.DictReader(data.decode().splitlines(), delimiter="\t"))[-1]
                self.assertEqual((row["name"], row["window_size"], row["skin"], row["page"]),
                                 (plan.CANDIDATE, "720x480", "forest", "proxies"))
                self.assertFalse(row.get("interaction"))
            with self.assertRaises(FileExistsError):
                plan.candidate(target, seed)
            with self.assertRaises(ValueError):
                plan.candidate(Path(tmp) / "second", target)

    def test_child_only_and_original_pair_inherited(self):
        for surface in plan.CANONICAL_MATRIX:
            path = plan.ROOT / f"scripts/capture-{surface}-matrix.sh"
            if surface == "nsh" and not path.exists():
                # A plan does not supply the native compositor backend.
                from accept_surface_interactions import run_capture
                with tempfile.TemporaryDirectory() as directory:
                    run, result = run_capture(surface, [], Path(directory))
                    self.assertIsNone(run)
                    self.assertEqual(result.returncode, 127)
                    self.assertIn("not been registered", result.stderr)
                continue
            subprocess.run(["bash", "-n", str(path)], check=True)
            source = path.read_text()
            launches = [line for line in source.splitlines() if 'setsid "$APP"' in line]
            self.assertEqual(len(launches), 1)
            for line in launches:
                self.assertIn('"${node_grid_env[@]}" setsid "$APP"', line)
            start = source.index("  local -a node_grid_env=")
            end = source.index("\n  fi", start) + 5
            program = '''set -eu
probe() {
  local name="$1" page=proxies skin=forest window_size=720x480
''' + source[start:end] + '''
  "${node_grid_env[@]}" bash -c 'echo "${INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE:-none}:${INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT:-none}"'
}
probe proxies-forest
probe "$1"
probe proxies-forest
export INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT=compact-list
probe "$1"
probe proxies-forest
'''
            output = subprocess.check_output(["bash", "-c", program, "_", plan.CANDIDATE],
                                             env={"PATH": "/usr/bin:/bin"}, text=True)
            self.assertEqual(output.splitlines(), ["none:none", "shared:grid", "none:none",
                                                   "shared:grid", "shared:compact-list"])


if __name__ == "__main__":
    unittest.main()
