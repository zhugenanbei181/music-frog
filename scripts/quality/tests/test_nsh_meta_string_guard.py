#!/usr/bin/env python3
"""Positive and negative contract tests for the NSH meta-string guard.

The guard's own `--self-test` proves each rule on one planted line. This file
proves the same rules from the outside, the way the structure gate runs them:
it loads the guard by path, feeds whole synthetic modules through
`module_findings`, and pins the *boundary* of every exemption so an exemption
can never quietly widen into an allowlist.

The published fact under test is "one fact, one field": a user-visible line
that glues two or more independent facts with a separator is a meta string,
while a diagnostic payload that arrived as one opaque string is not.
"""

from __future__ import annotations

import importlib.util
import pathlib
import sys
import unittest


QUALITY = pathlib.Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "nsh_meta_string_guard",
    QUALITY / "nsh-meta-string-guard.py",
)
GUARD = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = GUARD
SPEC.loader.exec_module(GUARD)

PAGE = GUARD.PAGES / "planted.rs"


def rules(source: str) -> list[str]:
    """The (rule@line) findings of one synthetic module."""
    with unittest.mock.patch(f"{__name__}.GUARD.read", return_value=source):
        return [
            f"{rule}@{line}"
            for _file, _function, rule, line, _expression in GUARD.module_findings(PAGE)
        ]


class MetaStringGuardTests(unittest.TestCase):
    # -- the rule bites -------------------------------------------------

    def test_a_two_fact_template_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn label(name: &str, count: usize) -> String {\n"
                '    format!("{name} · {count}")\n'
                "}\n"
            ),
            ["template@2"],
        )

    def test_a_three_fact_template_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn label(a: &str, b: &str, c: &str) -> String {\n"
                '    format!("{a} · {b} · {c}")\n'
                "}\n"
            ),
            ["template@2"],
        )

    def test_a_pipe_template_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn label(a: &str, b: &str) -> String {\n    format!("{}|{}", a, b)\n}\n'),
            ["template@2"],
        )

    def test_a_comma_template_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn label(a: &str, b: &str) -> String {\n    format!("{}, {}", a, b)\n}\n'),
            ["template@2"],
        )

    def test_a_join_of_different_facts_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn label(parts: &[String]) -> String {\n    parts.join(" · ")\n}\n'),
            ["join@2"],
        )

    def test_an_appended_separator_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn label(count: usize) -> String {\n"
                '    let mut summary = format!("{count}");\n'
                '    summary.push_str(" · ");\n'
                "    summary\n"
                "}\n"
            ),
            ["concat@3"],
        )

    def test_a_separator_between_two_calls_is_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn label() -> String {\n    update_copy() + " · " + &count.to_string()\n}\n'),
            ["concat@2"],
        )

    # -- the exemption stays narrow --------------------------------------

    def test_a_single_opaque_diagnostic_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn report(issue_line: &str) -> String {\n"
                '    format!("{issue_line} · {issue_line}")\n'
                "}\n"
            ),
            [],
        )

    def test_a_join_of_issue_lines_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn report() -> String {\n    report.issue_lines().join(" · ")\n}\n'),
            [],
        )

    def test_a_join_of_notes_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn trust() -> String {\n    studio.ca_trust.notes.join(" · ")\n}\n'),
            [],
        )

    def test_a_labelled_fact_beside_a_payload_is_still_a_meta_string(self) -> None:
        """One blob plus a label is two facts, so the exemption must not apply."""
        self.assertEqual(
            rules(
                "fn label(payload: &str) -> String {\n"
                '    format!("{} · {}", store::tr("nav_rules"), payload)\n'
                "}\n"
            ),
            ["template@2"],
        )

    def test_two_different_payloads_are_still_a_meta_string(self) -> None:
        """Two different blobs are two facts; only one repeated blob is a line."""
        self.assertEqual(
            rules(
                "fn label(issue_line: &str, raw: &str) -> String {\n"
                '    format!("{issue_line} · {raw}")\n'
                "}\n"
            ),
            ["template@2"],
        )

    def test_a_numeric_payload_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn path(x: f32, y: f32) -> String {\n"
                '    format!(" C {x:.2} {y:.2}, {x:.2} {y:.2}")\n'
                "}\n"
            ),
            [],
        )

    def test_an_identity_key_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "impl Row {\n    fn key(&self) -> String {\n"
                '        self.items.join("|")\n    }\n}\n'
            ),
            [],
        )

    def test_a_test_id_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn row() -> impl IntoElement {\n    button().test_id(&format!("{}-{}", id, suffix))\n}\n'),
            [],
        )

    def test_a_comma_list_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn names(values: &[String]) -> String {\n    values.join(", ")\n}\n'),
            [],
        )

    def test_a_single_fact_is_not_a_meta_string(self) -> None:
        self.assertEqual(rules('fn label(ms: u64) -> String {\n    format!("{ms} ms")\n}\n'), [])

    def test_a_newline_join_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules('fn lines(values: &[String]) -> String {\n    values.join("\\n")\n}\n'),
            [],
        )

    def test_a_comment_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "fn label(name: &str, count: usize) -> String {\n"
                '    // format!("{name} · {count}") was the old shape\n'
                "    name.to_owned()\n"
                "}\n"
            ),
            [],
        )

    def test_a_cfg_test_item_is_not_a_meta_string(self) -> None:
        self.assertEqual(
            rules(
                "#[cfg(test)]\nmod tests {\n    #[test]\n    fn joined() {\n"
                '        assert_eq!(format!("{a} · {b}"), "x · y");\n'
                "    }\n}\n"
            ),
            [],
        )

    def test_a_test_module_is_not_scanned(self) -> None:
        self.assertTrue(GUARD.is_test_module(pathlib.Path("pages/rules_tests.rs")))
        self.assertTrue(GUARD.is_test_module(pathlib.Path("pages/dns_tests.rs")))
        self.assertFalse(GUARD.is_test_module(pathlib.Path("pages/rules_rows.rs")))

    # -- the inventory only shrinks -------------------------------------

    def test_the_inventory_covers_every_live_meta_string(self) -> None:
        """Every remaining line is recorded: nothing hides outside the ratchet."""
        live = GUARD.live_findings()
        self.assertEqual(GUARD.covered(live), [])
        self.assertEqual(
            sum(count for count, _ in GUARD.ACCEPTED_META_STRINGS.values()),
            len(live),
        )

    def test_the_inventory_has_no_entries_for_this_streams_files(self) -> None:
        """This slice repaid every meta string in its owned page modules."""
        mine = {
            key
            for key in GUARD.ACCEPTED_META_STRINGS
            if any(
                key[0].endswith(f"/{name}")
                for name in (
                    "dns_panels.rs",
                    "dns_editors.rs",
                    "dns_resolvers.rs",
                    "rules_rows.rs",
                    "rules_statistics.rs",
                    "rules_tracer.rs",
                    "rules_providers.rs",
                )
            )
        }
        self.assertEqual(mine, set())

    def test_a_repaid_entry_is_reported(self) -> None:
        with unittest.mock.patch.dict(
            GUARD.ACCEPTED_META_STRINGS,
            {("planted.rs", "gone", "template"): (1, "no longer rendered")},
        ):
            notices = GUARD.stale_inventory()
        self.assertTrue(any("ACCEPTED_META_STRINGS" in notice for notice in notices), notices)

    def test_a_new_meta_string_is_not_covered(self) -> None:
        fresh = [("crates/infiltrator-nsh/src/pages/brand_new.rs", "line", "template", 3, "format!(...)")]
        self.assertEqual(GUARD.covered(fresh), fresh)


if __name__ == "__main__":
    unittest.main()
