"""Negative evidence-closure tests: deleting, renaming or misattributing an anchor fails."""
import unittest
from resolve_surface_evidence import discovered_tests, discovery_command, validate


class ClosureTests(unittest.TestCase):
    def setUp(self):
        self.specs = [{"id": "confirm", "required_paths": ["success", "cancel"], "nsh_page": "proxies", "slint_page": "proxies"}]
        self.manifest = [dict(feature_id="confirm", surface=s, status="pending", reason="pixels pending",
                              standard_scenario="confirm-standard", compact_scenario="confirm-compact")
                         for s in ("nsh", "slint")]
        self.evidence = [dict(feature_id="confirm", surface=s, level=level, status="anchored",
                              test_id=f"{s}::tests::cancel", paths="success,cancel", reason="-")
                         for s in ("nsh", "slint") for level in ("contract", "scenario")]
        self.discovery = {f"{s}::tests::cancel": f"infiltrator-{s}"
                         for s in ("nsh", "slint")}

    def report(self, **overrides):
        args = dict(manifest=self.manifest, evidence=self.evidence, catalogue=self.specs, discovery=self.discovery)
        args.update(overrides)
        return validate(**args)

    def test_live_discovery_builds_only_registered_owners_in_scope(self):
        evidence = [
            dict(surface="slint", status="anchored", test_id="infiltrator-slint::widget"),
            dict(surface="nsh", status="anchored", test_id="infiltrator-contract::shared"),
            dict(surface="nsh", status="pending", test_id="-"),
        ]
        command = discovery_command(evidence, ("nsh",))
        self.assertIn("infiltrator-nsh", command)
        self.assertIn("infiltrator-contract", command)
        self.assertNotIn("infiltrator-slint", command)
        self.assertNotIn("--features", command)
        self.assertNotIn("--workspace", command)

    def test_an_archived_surface_cannot_appear_in_the_live_registry(self):
        self.manifest[0]["surface"] = "retired"
        self.assertEqual(self.report()["status"], "fail")

    def test_unverified_anchors_cannot_close_even_with_both_pngs(self):
        receipts = {("confirm", s, v) for s in ("nsh", "slint") for v in ("standard", "compact")}
        report = self.report(receipts=receipts, discovery={}, covered_packages=())
        self.assertTrue(report["unverified"])
        self.assertEqual(report["aligned"], [])
        self.assertFalse(report["complete"])

    def test_exact_discovery_is_not_complete_parity(self):
        report = self.report()
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["pending"], [["confirm", "nsh"], ["confirm", "slint"]])
        self.assertFalse(report["complete"])
        self.assertEqual(self.report(require_complete=True)["status"], "fail")

    def test_deleted_or_renamed_test_fails_closed(self):
        discovery = {"nsh::tests::renamed": "infiltrator-nsh", "slint::tests::cancel": "infiltrator-slint"}
        report = self.report(discovery=discovery)
        self.assertEqual(len(report["dangling"]), 2)
        self.assertEqual(report["status"], "fail")

    def test_other_package_with_same_test_name_cannot_satisfy_anchor(self):
        self.discovery["slint::tests::cancel"] = "infiltrator-nsh"
        self.assertEqual(self.report()["status"], "fail")

    def test_duplicate_or_missing_peer_cell_is_rejected(self):
        self.assertEqual(self.report(manifest=self.manifest + [self.manifest[0]])["status"], "fail")
        self.assertEqual(self.report(manifest=self.manifest[:1])["status"], "fail")
        self.assertEqual(self.report(evidence=self.evidence[:3])["status"], "fail")

    def test_unknown_feature_and_incomplete_cancel_path_are_rejected(self):
        self.assertEqual(self.report(catalogue=[{"id": "other", "required_paths": ["success"]}])["status"], "fail")
        self.evidence[1]["paths"] = "success"
        self.assertEqual(self.report()["status"], "fail")

    def test_pending_cannot_hide_an_anchor_or_become_ready(self):
        self.evidence[1].update(status="pending", test_id="-", paths="-", reason="missing cancellation")
        self.manifest[0]["status"] = "ready"
        report = self.report()
        self.assertEqual(report["status"], "fail")
        self.assertTrue(any("scenario evidence" in error for error in report["invalid"]))
        self.assertTrue(any("pixels" in error for error in report["invalid"]))
        self.evidence[1]["test_id"] = "nsh::tests::cancel"
        self.assertTrue(any("cannot carry an anchor" in error for error in self.report()["invalid"]))

    def test_ready_requires_both_verified_viewports(self):
        for row in self.manifest:
            row["status"] = "ready"
        receipts = {( "confirm", s, v) for s in ("nsh", "slint") for v in ("standard", "compact")}
        self.assertTrue(self.report(receipts=receipts)["complete"])
        receipts.remove(("confirm", "slint", "compact"))
        self.assertEqual(self.report(receipts=receipts)["status"], "fail")

    def test_a_ready_cell_outside_the_acceptance_scope_is_reported_not_judged(self):
        # A single-surface acceptance never captures the other surface,
        # so it cannot hold their pixels or run their anchors.  Judging them
        # here would turn every scoped run red for facts it did not measure.
        for row in self.manifest:
            row["status"] = "ready"
        receipts = {("confirm", "nsh", viewport) for viewport in ("standard", "compact")}
        report = self.report(receipts=receipts, accepted_surfaces=("nsh",),
                             require_surfaces=("nsh",), require_features=("confirm",))
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["invalid"], [])
        self.assertTrue(any("outside acceptance scope" in finding
                            for finding in report["out_of_scope_findings"]))
        # The scoped surface is still held to both viewports.
        receipts.remove(("confirm", "nsh", "compact"))
        scoped = self.report(receipts=receipts, accepted_surfaces=("nsh",),
                             require_surfaces=("nsh",), require_features=("confirm",))
        self.assertEqual(scoped["status"], "fail")
        self.assertTrue(any("compact pixels" in error for error in scoped["invalid"]))

    def test_out_of_scope_anchors_are_not_reported_as_unverified(self):
        report = self.report(discovery={"nsh::tests::cancel": "infiltrator-nsh"},
                             accepted_surfaces=("nsh",))
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["unverified"], [])
        self.assertEqual(report["dangling"], [])

    def test_mihomo_config_can_own_a_contract_anchor(self):
        for row in self.evidence:
            if row["surface"] == "nsh" and row["level"] == "contract":
                row["test_id"] = "mihomo-config::profile_section_parser::tests::cancel"
        report = self.report(discovery={**self.discovery,
                                        "mihomo-config::profile_section_parser::tests::cancel": "mihomo-config"},
                             accepted_surfaces=("nsh",))
        self.assertEqual(report["status"], "pass")

    def test_slint_scenario_anchor_requires_a_carrier_page(self):
        self.specs[0]["slint_page"] = ""
        report = self.report()
        self.assertEqual(report["status"], "fail")
        self.assertTrue(any("carrier page" in error for error in report["invalid"]))

    def test_discovery_uses_binary_package_and_excludes_ignored_tests(self):
        payload = {"rust-suites": {"nsh": {"package-name": "infiltrator-nsh",
                   "testcases": {"tests::cancel": {"ignored": False}, "tests::ignored": {"ignored": True}}}}}
        self.assertEqual(discovered_tests(payload), {"nsh::tests::cancel": "infiltrator-nsh"})
        with self.assertRaises(ValueError):
            discovered_tests({"rust-suites": {}})


if __name__ == "__main__":
    unittest.main()
