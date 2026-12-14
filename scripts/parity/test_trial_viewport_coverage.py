import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import trial_viewport_coverage as trial


class TrialCoverageTests(unittest.TestCase):
    def setUp(self):
        self.contract = json.loads((trial.ROOT / trial.EXPORT).read_text(encoding="utf-8"))
        self.frames = [dict(size=size, chrome={"page_margin_px": 16}, nav_tail_pct=0.0)
                       for size in ("720x480", "1180x780", "1440x900", "1600x1200")]
        self.frames.append(dict(size="400x800", chrome={"page_margin_px": 16}))

    def test_dropping_whole_measured_tiers_and_bands_is_detected(self):
        self.assertEqual(trial.tier_coverage_findings(self.frames, self.contract), [])
        for prefix, key, dimension, index in (
                ("width:", "tiers", "width", 0), ("height:", "bands", "height", 1)):
            groups = (self.contract["tiers"] if key == "tiers" else
                      self.contract["navigation_limits"]["nav_tail_limits"]["bands"])
            for group in groups:
                lo, hi = group[f"min_{dimension}_px"], group[f"max_{dimension}_px"]
                keep = [f for f in self.frames
                        if not lo <= int(f["size"].split("x")[index]) < (hi or float("inf"))]
                self.assertIn(prefix + group["id"], trial.tier_coverage_findings(keep, self.contract))

    def test_reference_height_requires_an_actual_rail_measurement(self):
        del self.frames[3]["nav_tail_pct"]
        self.assertIn("height:reference", trial.tier_coverage_findings(self.frames, self.contract))

    def test_missing_chrome_is_not_a_tier_receipt(self):
        self.frames[-1]["chrome"] = None
        self.assertIn("width:compact", trial.tier_coverage_findings(self.frames, self.contract))
