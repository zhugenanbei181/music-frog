"""Positive and negative fixtures for engine operation declarations."""

import copy
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location(
    "adapter_operation_declarations_guard",
    ROOT / "scripts/quality/adapter-operation-declarations-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GUARD)


class AdapterOperationDeclarationGuardTests(unittest.TestCase):
    def setUp(self):
        self.catalog = [
            {"category": "profile", "operation": "validate"},
            {"category": "outbound", "operation": "list"},
        ]
        self.evidence = {
            "schema_version": 2,
            "engine": "fixture",
            "assets": [
                {
                    "version": "v1.0.0",
                    "binary_target": "x86_64-unknown-linux-gnu",
                    "adapter_revision": 1,
                    "operations": ["profile.validate"],
                },
                {
                    "version": "v1.0.1",
                    "binary_target": "x86_64-unknown-linux-gnu",
                    "adapter_revision": 1,
                    "operations": ["profile.validate"],
                },
            ],
        }
        self.declaration = {
            "schema_version": 1,
            "engine": "fixture",
            "operations": [
                {
                    "operation": self.catalog[0],
                    "support": {
                        "status": "supported",
                        "evidence_id": "profile.validate",
                    },
                },
                {
                    "operation": self.catalog[1],
                    "support": {
                        "status": "evidence_open",
                        "reason": "real operation evidence is open",
                    },
                },
            ],
        }

    def test_current_engine_declarations_cover_all_core_operations(self):
        self.assertEqual(GUARD.source_problems(ROOT), [])

    def test_concord_lock_rejects_cross_target_build_and_digest_drift(self):
        spec = GUARD.ENGINE_ADAPTERS["concord"]
        evidence = GUARD.load_json(ROOT / spec["evidence"])
        self.assertEqual(GUARD.concord_evidence_problems(evidence), [])
        observed, = [a for a in evidence["assets"] if a["operations"]]
        self.assertEqual(observed["binary_target"], "x86_64-unknown-linux-gnu")
        self.assertEqual(set(observed["operations"]), {
            "outbound.list", "outbound.select", "routing.get_intent", "routing.set_intent",
        })
        for field, invalid in (
            ("version", "v0.1.0+3"), ("adapter_revision", 2), ("binary_sha256", ""),
            ("operations", observed["operations"] + ["outbound.probe"]),
        ):
            with self.subTest(field=field):
                modified = dict(observed, **{field: invalid})
                self.assertTrue(GUARD.concord_evidence_problems({"assets": [modified]}))
        other = next(a for a in evidence["assets"] if not a["operations"])
        other["operations"] = observed["operations"]
        self.assertTrue(GUARD.concord_evidence_problems(evidence))

    def test_concord_cannot_claim_unbound_version_owner_or_outbound_probe(self):
        spec = GUARD.ENGINE_ADAPTERS["concord"]
        evidence = GUARD.load_json(ROOT / spec["evidence"])
        declarations = GUARD.load_json(ROOT / spec["declaration"])
        catalog = [record["operation"] for record in declarations["operations"]]
        for key, support in (
            (("version", "inspect"), {"status": "owner_managed", "owner": "version_management"}),
            (("outbound", "probe"), {"status": "supported", "evidence_id": "outbound.probe"}),
            (("lifecycle", "start"), {"status": "unsupported", "reason": "not bound"}),
        ):
            changed = copy.deepcopy(declarations)
            record = next(r for r in changed["operations"] if GUARD.operation_key(r["operation"]) == key)
            record["support"] = support
            problems = GUARD.validate_declaration("concord", changed, catalog, evidence)
            self.assertTrue(any("in the Concord composition" in p for p in problems), problems)

    def test_scope_bound_mihomo_logs_stream_uses_typed_runtime_stream_port(self):
        spec = GUARD.ENGINE_ADAPTERS["mihomo"]
        declaration = GUARD.load_json(ROOT / spec["declaration"])
        evidence = GUARD.load_json(ROOT / spec["evidence"])
        desktop_runtime = (ROOT / "crates/infiltrator-desktop/src/runtime/ports.rs").read_text()
        mihomo_stream = (ROOT / "crates/mihomo-api/src/runtime_stream.rs").read_text()
        stream = next(
            item
            for item in declaration["operations"]
            if item["operation"] == {"category": "logs", "operation": "stream"}
        )
        self.assertEqual(
            stream["support"],
            {"status": "supported", "evidence_id": "logs.stream"},
        )
        self.assertTrue(
            all("logs.stream" in asset["operations"] for asset in evidence["assets"])
        )
        self.assertIn("fn runtime_stream_port(&self) -> Arc<dyn RuntimeStreamPort>", desktop_runtime)
        self.assertIn("MihomoRuntimeStreamPort::new(", desktop_runtime)
        self.assertGreaterEqual(
            mihomo_stream.count("self.validate_scope(&scope, Capability::Logs)?;"),
            2,
        )
        self.assertIn(".stream_logs_events(level.as_deref())", mihomo_stream)
        self.assertIn("Ok(active_scope) if active_scope == scope =>", mihomo_stream)

    def test_registered_evidence_and_explicit_open_status_are_valid(self):
        self.assertEqual(
            GUARD.validate_declaration(
                "fixture", self.declaration, self.catalog, self.evidence
            ),
            [],
        )

    def test_known_engine_evidence_open_requires_audited_production_composition(self):
        cases = [
            ("mihomo", "dns", "query", True),
            ("mihomo", "dns", "read_configuration", False),
            ("sing-box", "profile", "validate", False),
        ]
        for engine, category, name, production_composed in cases:
            operation = {"category": category, "operation": name}
            declaration = {
                "schema_version": 1,
                "engine": engine,
                "operations": [
                    {
                        "operation": operation,
                        "support": {
                            "status": "evidence_open",
                            "reason": "real binary evidence has not been recorded",
                        },
                    }
                ],
            }
            evidence = {
                "schema_version": 2,
                "engine": engine,
                "assets": [
                    {
                        "version": "v1.0.0",
                        "binary_target": "x86_64-unknown-linux-gnu",
                        "adapter_revision": 1,
                        "operations": [],
                    }
                ],
            }
            problems = GUARD.validate_declaration(
                engine, declaration, [operation], evidence
            )
            with self.subTest(engine=engine, operation=f"{category}.{name}"):
                if production_composed:
                    self.assertEqual(problems, [])
                else:
                    self.assertTrue(
                        any("no audited production composition" in problem for problem in problems)
                    )

            if not production_composed:
                declaration["operations"][0]["support"] = {
                    "status": "unsupported",
                    "reason": "no production engine owner is registered",
                }
                self.assertEqual(
                    GUARD.validate_declaration(engine, declaration, [operation], evidence),
                    [],
                )

    def test_sing_box_supported_operations_are_target_scoped_and_product_composed(self):
        spec = GUARD.ENGINE_ADAPTERS["sing-box"]
        declaration = GUARD.load_json(ROOT / spec["declaration"])
        evidence = GUARD.load_json(ROOT / spec["evidence"])
        supported = {
            (
                item["operation"]["category"],
                item["operation"]["operation"],
            ): item["support"]
            for item in declaration["operations"]
            if item["support"]["status"] == "supported"
        }
        self.assertEqual(
            supported,
            {
                ("outbound", "list"): {
                    "status": "supported",
                    "evidence_id": "outbound.list",
                },
                ("outbound", "select"): {
                    "status": "supported",
                    "evidence_id": "outbound.select",
                },
                ("outbound", "probe"): {
                    "status": "supported",
                    "evidence_id": "outbound.probe",
                },
                ("proxy_control", "get_routing_intent"): {
                    "status": "supported",
                    "evidence_id": "routing.get_intent",
                },
                ("connection", "list"): {
                    "status": "supported",
                    "evidence_id": "connection.list",
                },
                ("connection", "close"): {
                    "status": "supported",
                    "evidence_id": "connection.close",
                },
            },
        )
        linux = next(
            asset
            for asset in evidence["assets"]
            if asset["binary_target"] == "x86_64-unknown-linux-gnu"
        )
        self.assertEqual(
            set(linux["operations"]),
            {
                "outbound.list",
                "outbound.select",
                "outbound.probe",
                "routing.get_intent",
                "connection.list",
                "connection.close",
            },
        )
        for asset in evidence["assets"]:
            if asset is linux:
                continue
            self.assertEqual(
                asset["operations"],
                [],
                "unproven sing-box targets must not inherit the Linux evidence",
            )

    def test_sing_box_provider_block_must_advertise_every_supported_operation(self):
        composition = (ROOT / "crates/infiltrator-desktop/src/composition.rs").read_text()
        self.assertEqual(GUARD.singbox_provider_block_problems(composition), [])
        for operation in GUARD.SING_BOX_COMPOSED_OPERATIONS:
            marker = "SingBoxCoreCapabilityProvider::new("
            prefix, suffix = composition.split(marker, 1)
            changed = prefix + marker + suffix.replace(operation, "", 1)
            self.assertTrue(
                any(
                    operation in problem
                    for problem in GUARD.singbox_provider_block_problems(changed)
                )
            )

    def test_sing_box_0_70_scope_excludes_provider_and_geo_but_supports_connections(self):
        spec = GUARD.ENGINE_ADAPTERS["sing-box"]
        declaration = GUARD.load_json(ROOT / spec["declaration"])
        by_operation = {
            (
                item["operation"]["category"],
                item["operation"]["operation"],
            ): item["support"]
            for item in declaration["operations"]
        }
        for operation in (
            ("provider", "list_proxy"),
            ("provider", "update_proxy"),
            ("provider", "healthcheck_proxy"),
            ("provider", "list_rule"),
            ("provider", "update_rule"),
            ("geo", "update_databases"),
        ):
            support = by_operation[operation]
            self.assertEqual(support["status"], "unsupported")
            self.assertTrue(
                support["reason"].startswith("0.70 does not include"),
                f"{operation} must carry the explicit 0.70 exclusion",
            )
        for operation in (("connection", "list"), ("connection", "close")):
            support = by_operation[operation]
            self.assertEqual(support["status"], "supported")
            self.assertEqual(support["evidence_id"], ".".join(operation))

    def test_sing_box_supported_operations_require_command_wiring(self):
        composition = (ROOT / "crates/infiltrator-desktop/src/composition.rs").read_text()
        runtime = (ROOT / "crates/infiltrator-desktop/src/singbox_runtime.rs").read_text()
        surface = (ROOT / "crates/infiltrator-desktop/src/surface.rs").read_text()
        self.assertEqual(
            GUARD.singbox_command_wiring_problems(composition, runtime, surface), []
        )
        self.assertTrue(
            GUARD.singbox_command_wiring_problems(
                composition,
                runtime.replace(".with_outbound(OutboundApplication::new(outbound_port))", ""),
                surface,
            )
        )
        self.assertTrue(
            GUARD.singbox_command_wiring_problems(
                composition, runtime.replace("desktop_core_command_application(", ""), surface
            )
        )
        self.assertTrue(
            GUARD.singbox_command_wiring_problems(
                composition, runtime, surface.replace("core.outbound_port()", "")
            )
        )
        self.assertTrue(
            GUARD.singbox_command_wiring_problems(
                composition,
                runtime.replace(".with_connections(connections)", ""),
                surface,
            )
        )
        self.assertTrue(
            GUARD.singbox_command_wiring_problems(
                composition,
                runtime,
                surface.replace("reader.with_connection_port(port)", ""),
            )
        )

    def test_sing_box_connection_support_requires_a_real_smoke_proof(self):
        smoke = (ROOT / "scripts/core-backend-smoke-singbox.sh").read_text()
        real_process = (
            ROOT
            / "crates/infiltrator-composition/tests/singbox_real_process_smoke.rs"
        ).read_text()
        self.assertEqual(
            GUARD.singbox_connection_evidence_problems(smoke, real_process), []
        )
        self.assertTrue(
            GUARD.singbox_connection_evidence_problems(
                smoke.replace("singbox_connections", ""),
                real_process,
            )
        )
        self.assertTrue(
            GUARD.singbox_connection_evidence_problems(
                smoke,
                real_process.replace("ConnectionControlTarget::All", ""),
            )
        )

    def test_evidence_ids_do_not_make_uncomposed_operations_supported(self):
        cases = [
            ("sing-box", {"category": "profile", "operation": "validate"}),
            ("mihomo", {"category": "dns", "operation": "read_configuration"}),
            ("mihomo", {"category": "profile", "operation": "validate"}),
            ("mihomo", {"category": "profile", "operation": "apply"}),
        ]
        for engine, operation in cases:
            evidence_id = GUARD.evidence_operation_id(
                (operation["category"], operation["operation"])
            )
            declaration = {
                "schema_version": 1,
                "engine": engine,
                "operations": [
                    {
                        "operation": operation,
                        "support": {
                            "status": "supported",
                            "evidence_id": evidence_id,
                        },
                    }
                ],
            }
            evidence = {
                "schema_version": 2,
                "engine": engine,
                "assets": [
                    {
                        "version": "v1.0.0",
                        "binary_target": "x86_64-unknown-linux-gnu",
                        "adapter_revision": 1,
                        "operations": [evidence_id],
                    }
                ],
            }
            problems = GUARD.validate_declaration(
                engine, declaration, [operation], evidence
            )
            with self.subTest(engine=engine, operation=operation):
                self.assertTrue(
                    any("production" in problem for problem in problems)
                )

    def test_historical_profile_binary_ids_can_remain_locked_while_core_ops_are_unsupported(self):
        for operation, evidence_id in [
            ({"category": "profile", "operation": "validate"}, "profile.validate"),
            ({"category": "profile", "operation": "apply"}, "profile.apply"),
        ]:
            declaration = {
                "schema_version": 1,
                "engine": "mihomo",
                "operations": [
                    {
                        "operation": operation,
                        "support": {
                            "status": "unsupported",
                            "reason": "CORE-013.4 native transaction port is not composed",
                        },
                    }
                ],
            }
            evidence = {
                "schema_version": 2,
                "engine": "mihomo",
                "assets": [
                    {
                        "version": "v1.19.33",
                        "binary_target": "x86_64-unknown-linux-gnu",
                        "adapter_revision": 1,
                        "operations": [evidence_id],
                    }
                ],
            }
            with self.subTest(operation=operation):
                self.assertEqual(
                    GUARD.validate_declaration("mihomo", declaration, [operation], evidence),
                    [],
                )

    def test_owner_managed_status_requires_the_registered_typed_owner(self):
        catalog = [
            {"category": "lifecycle", "operation": "start"},
            {"category": "version", "operation": "rollback"},
        ]
        declaration = {
            "schema_version": 1,
            "engine": "fixture",
            "operations": [
                {
                    "operation": catalog[0],
                    "support": {"status": "owner_managed", "owner": "core_lifecycle"},
                },
                {
                    "operation": catalog[1],
                    "support": {
                        "status": "owner_managed",
                        "owner": "version_management",
                    },
                },
            ],
        }
        self.assertEqual(
            GUARD.validate_declaration("fixture", declaration, catalog, self.evidence),
            [],
        )

        wrong_owner = copy.deepcopy(declaration)
        wrong_owner["operations"][0]["support"]["owner"] = "version_management"
        self.assertTrue(
            any(
                "does not match `core_lifecycle`" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", wrong_owner, catalog, self.evidence
                )
            )
        )

        engine_operation = copy.deepcopy(declaration)
        engine_operation["operations"][0]["operation"] = self.catalog[1]
        self.assertTrue(
            any(
                "no owner-managed authority" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", engine_operation, self.catalog, self.evidence
                )
            )
        )

    def test_missing_and_duplicate_operations_are_rejected(self):
        missing = copy.deepcopy(self.declaration)
        missing["operations"].pop()
        self.assertTrue(
            any(
                "omits CoreOperation entries" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", missing, self.catalog, self.evidence
                )
            )
        )

        duplicate = copy.deepcopy(self.declaration)
        duplicate["operations"].append(copy.deepcopy(duplicate["operations"][0]))
        self.assertTrue(
            any(
                "duplicates profile.validate" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", duplicate, self.catalog, self.evidence
                )
            )
        )

    def test_string_actions_and_boolean_support_states_are_rejected(self):
        string_action = copy.deepcopy(self.declaration)
        string_action["operations"][0]["operation"] = "profile.validate"
        self.assertTrue(
            any(
                "CoreOperation tagged enum shape" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", string_action, self.catalog, self.evidence
                )
            )
        )

        boolean_state = copy.deepcopy(self.declaration)
        boolean_state["operations"][0]["support"]["status"] = True
        self.assertTrue(
            any(
                "status must be an enum string" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", boolean_state, self.catalog, self.evidence
                )
            )
        )

        action_field = copy.deepcopy(self.declaration)
        action_field["operations"][0]["action"] = "validate"
        self.assertTrue(
            any(
                "typed operation and support variant" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", action_field, self.catalog, self.evidence
                )
            )
        )

    def test_supported_operation_must_match_registered_engine_evidence(self):
        wrong_operation = copy.deepcopy(self.declaration)
        wrong_operation["operations"][0]["support"]["evidence_id"] = "outbound.list"
        self.assertTrue(
            any(
                "does not match its typed operation" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", wrong_operation, self.catalog, self.evidence
                )
            )
        )

        unregistered = copy.deepcopy(self.declaration)
        unregistered["operations"][0]["support"]["evidence_id"] = "profile.apply"
        self.assertTrue(
            any(
                "not registered in the engine lock" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", unregistered, self.catalog, self.evidence
                )
            )
        )

    def test_target_scoped_evidence_assets_require_registered_target_and_revision(self):
        partial_lock = copy.deepcopy(self.evidence)
        partial_lock["assets"][1]["operations"] = []
        self.assertEqual(
            GUARD.validate_declaration("fixture", self.declaration, self.catalog, partial_lock),
            [],
        )

        missing_target = copy.deepcopy(self.evidence)
        missing_target["assets"][0]["binary_target"] = "unsupported-platform"
        self.assertTrue(
            any(
                "unregistered binary_target" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", self.declaration, self.catalog, missing_target
                )
            )
        )

        stale_adapter = copy.deepcopy(self.evidence)
        stale_adapter["assets"][0]["adapter_revision"] = 0
        self.assertTrue(
            any(
                "positive adapter_revision" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", self.declaration, self.catalog, stale_adapter
                )
            )
        )

        duplicate_scope = copy.deepcopy(self.evidence)
        duplicate_scope["assets"][1] = copy.deepcopy(duplicate_scope["assets"][0])
        self.assertTrue(
            any(
                "duplicates a version/target/revision scope" in problem
                for problem in GUARD.validate_declaration(
                    "fixture", self.declaration, self.catalog, duplicate_scope
                )
            )
        )

    def test_unsupported_and_evidence_open_require_reasons(self):
        for status in ("unsupported", "evidence_open"):
            with self.subTest(status=status):
                changed = copy.deepcopy(self.declaration)
                changed["operations"][1]["support"] = {"status": status, "reason": " "}
                self.assertTrue(
                    any(
                        f"{status} reason must be non-empty" in problem
                        for problem in GUARD.validate_declaration(
                            "fixture", changed, self.catalog, self.evidence
                        )
                    )
                )

    def test_new_adapter_package_without_engine_mapping_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            contract = root / GUARD.CORE_OPERATIONS_SOURCE
            contract.parent.mkdir(parents=True)
            shutil.copyfile(ROOT / GUARD.CORE_OPERATIONS_SOURCE, contract)
            for engine, spec in GUARD.ENGINE_ADAPTERS.items():
                package = spec["package"]
                package_root = root / "crates" / package
                package_root.mkdir(parents=True)
                (package_root / "Cargo.toml").write_text(
                    f"[package]\nname = \"{package}\"\nversion = \"0.1.0\"\n",
                    encoding="utf-8",
                )
                for key in ("declaration", "evidence"):
                    source = ROOT / spec[key]
                    destination = root / spec[key]
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(source, destination)
            new_adapter = root / "crates/new-engine-adapter"
            new_adapter.mkdir(parents=True)
            (new_adapter / "Cargo.toml").write_text(
                '[package]\nname = "new-engine-adapter"\nversion = "0.1.0"\n',
                encoding="utf-8",
            )

            problems = GUARD.source_problems(root)
            self.assertTrue(
                any("new-engine-adapter" in problem and "no registered declaration mapping" in problem
                    for problem in problems)
            )
            (root / GUARD.ENGINE_ADAPTERS["mihomo"]["declaration"]).unlink()
            missing_declaration = GUARD.source_problems(root)
            self.assertTrue(
                any("adapter declaration is missing" in problem for problem in missing_declaration)
            )


if __name__ == "__main__":
    unittest.main()
