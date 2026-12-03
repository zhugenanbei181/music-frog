"""Regression checks for shared Rust and product-PO localization coverage."""
import importlib.util
import json
from pathlib import Path
import re
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'scripts/quality'))
spec = importlib.util.spec_from_file_location('i18n_guard', ROOT / 'scripts/quality/i18n-guard.py')
guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guard)

SLINT_UI = ROOT / 'crates/infiltrator-slint/ui'
SLINT_TR_LITERAL = re.compile(r'@tr\(\s*("(?:[^"\\]|\\.)*")')


def slint_ui_tr_msgids() -> set[str]:
    """Derive the localizable Slint msgids straight from the product Slint UI tree.

    The guard owns the production scan; this second derivation is the test
    oracle, so the assertion follows the tree instead of pinning a count that
    every copy edit invalidates.
    """
    msgids: set[str] = set()
    for path in sorted(SLINT_UI.rglob('*.slint')):
        for literal in SLINT_TR_LITERAL.findall(path.read_text(encoding='utf-8')):
            msgids.add(json.loads(literal))
    return msgids


class LocalizationCoverageTests(unittest.TestCase):
    def test_runtime_handlers_and_shared_interpolation_are_covered(self):
        scan_roots = {path.relative_to(ROOT) for path in guard.VIEW_SCAN_DIRS}
        self.assertIn(Path('crates/infiltrator-iced/src'), scan_roots)
        iced_source = Path('crates/infiltrator-iced/src')
        self.assertTrue(Path('crates/infiltrator-iced/src/update').is_relative_to(iced_source))
        self.assertTrue(Path('crates/infiltrator-iced/src/state').is_relative_to(iced_source))
        source = 'localize(&locale, "runtime_failure", &[("reason", data)])'
        self.assertEqual(guard.INTERPOLATION_REF_PATTERN.findall(source), ['runtime_failure'])
        source = 'localize(locale, "runtime_failure", &[])'
        self.assertEqual(guard.INTERPOLATION_REF_PATTERN.findall(source), ['runtime_failure'])

    def test_test_gated_import_does_not_hide_the_following_production_view(self):
        source = '#[cfg(test)]\nuse fixture::{One, Two};\nfn view() { Text("真实文案"); }'
        code = guard.production_code(source)
        self.assertNotIn('fixture', code)
        self.assertIn('真实文案', code)

    def test_test_module_is_skipped_without_hiding_production_after_it(self):
        source = '#[cfg(test)]\nmod tests { fn sample() { let input = "夹具"; } }\nfn view() { Text("真实文案"); }'
        code = guard.production_code(source)
        self.assertNotIn('夹具', code)
        self.assertIn('真实文案', code)

    def test_urls_raw_strings_and_nested_comments_keep_their_correct_boundaries(self):
        source = '/* outside /* "注释" */ still outside */\nfn view() { Text("粘贴 https://example.test/链接"); Text(r#"多行\n文案"#); }'
        code = guard.production_code(source)
        self.assertNotIn('注释', code)
        self.assertIn('https://example.test/链接', code)
        self.assertIn('多行\n文案', code)

    def test_shared_product_message_ids_are_localized_calls_not_hardcoded_copy(self):
        source = 'fn view() { let copy = Lang("en").tr("VPN 已连接"); let bad = "未翻译"; }'
        failures = guard.untranslated_cjk_literals(guard.production_code(source))
        self.assertEqual(failures, [(1, '未翻译')])
        keys = guard.product_catalog_keys()
        self.assertIn('VPN 已连接', keys)
        self.assertIn('public_ip_ready', keys)

    def test_product_catalogs_have_locale_and_placeholder_parity(self):
        self.assertEqual(guard.check_product_catalogs(), [])

    def test_every_compiler_driven_slint_message_has_a_product_catalog_entry(self):
        msgids = guard.slint_tr_msgids()
        self.assertEqual(msgids, slint_ui_tr_msgids())
        self.assertIn('内存信息', msgids)
        self.assertEqual(guard.check_slint_tr_catalog(), [])

    def test_every_slint_translation_site_reaches_the_catalog_inventory(self):
        msgids = guard.slint_tr_msgids()
        for path in sorted(SLINT_UI.rglob('*.slint')):
            source = path.read_text(encoding='utf-8')
            if '@tr(' not in source:
                continue
            local = {json.loads(literal) for literal in SLINT_TR_LITERAL.findall(source)}
            self.assertTrue(
                local,
                f'{path.relative_to(ROOT)}: @tr site without a localizable msgid',
            )
            self.assertTrue(
                local <= msgids,
                f'{path.relative_to(ROOT)}: @tr msgids missing from the catalog inventory: '
                f'{sorted(local - msgids)}',
            )

    def test_a_missing_compiler_driven_catalog_entry_is_caught(self):
        catalogs = {
            locale: dict(guard.extract_po_catalog(path))
            for locale, path in guard.PRODUCT_CATALOGS.items()
        }
        del catalogs['en-US']['内存信息']
        catalogs_by_name = {
            'en.po': catalogs['en-US'],
            'zh.po': catalogs['zh-CN'],
        }
        with patch.object(guard, 'PRODUCT_CATALOGS', {
            'en-US': Path('en.po'), 'zh-CN': Path('zh.po'),
        }), patch.object(guard, 'extract_po_catalog',
                         side_effect=lambda path: catalogs_by_name[path.name]):
            failures = guard.check_slint_tr_catalog()
        self.assertIn("product en-US catalog missing Slint @tr msgid '内存信息'", failures)

    def test_an_english_catalog_translation_may_not_fall_back_to_cjk(self):
        catalogs = {
            locale: dict(guard.extract_po_catalog(path))
            for locale, path in guard.PRODUCT_CATALOGS.items()
        }
        catalogs['en-US']['内存信息'] = '内存信息'
        catalogs_by_name = {
            'en.po': catalogs['en-US'],
            'zh.po': catalogs['zh-CN'],
        }
        with patch.object(guard, 'PRODUCT_CATALOGS', {
            'en-US': Path('en.po'), 'zh-CN': Path('zh.po'),
        }), patch.object(guard, 'extract_po_catalog',
                         side_effect=lambda path: catalogs_by_name[path.name]):
            failures = guard.check_slint_tr_catalog()
        self.assertIn(
            "product en-US catalog has CJK @tr translation for '内存信息'", failures)

    def test_the_retired_catalog_debt_inventory_stays_empty(self):
        self.assertFalse(hasattr(guard, 'top_title_msgids'))
        self.assertEqual(guard.check_slint_tr_debt(), [])
        debt = set(json.loads((ROOT / 'scripts/quality/slint_tr_catalog_debt.json').read_text())['missing_msgids'])
        self.assertEqual(debt, set())

    def test_dashboard_projection_cannot_smuggle_localized_copy_into_data(self):
        self.assertEqual(guard.check_dashboard_projection_locale_boundary(), [])
        projection = guard.DASHBOARD_PROJECTION.relative_to(ROOT)
        source = (ROOT / projection).read_text()
        planted = source.replace(
            'pub quality: QualityObservation,',
            'pub quality: QualityObservation,\n    pub quality_tag: String,',
            1,
        )
        original_read = guard.read
        with patch.object(guard, 'read', side_effect=lambda path, *args, **kwargs:
                          planted if path == projection
                          else original_read(path, *args, **kwargs)):
            failures = guard.check_dashboard_projection_locale_boundary()
        self.assertTrue(
            any('localized string fields' in item for item in failures),
            failures,
        )

    def test_an_english_dashboard_value_cannot_fall_back_to_a_cjk_template(self):
        catalogs = {
            locale: dict(guard.extract_po_catalog(path))
            for locale, path in guard.PRODUCT_CATALOGS.items()
        }
        catalogs['en-US']['峰值 {value}'] = '峰值 {value}'
        catalogs_by_name = {
            'en.po': catalogs['en-US'],
            'zh.po': catalogs['zh-CN'],
        }
        with patch.object(guard, 'PRODUCT_CATALOGS', {
            'en-US': Path('en.po'), 'zh-CN': Path('zh.po'),
        }), patch.object(guard, 'extract_po_catalog',
                         side_effect=lambda path: catalogs_by_name[path.name]):
            failures = guard.check_product_catalogs()
        self.assertTrue(
            any("en-US catalog has CJK text for '峰值 {value}'" in item
                for item in failures),
            failures,
        )

    def test_a_new_uncovered_slint_msg_is_caught_by_the_catalog_guard(self):
        with patch.object(guard, 'slint_tr_msgids',
                          return_value=guard.slint_tr_msgids() | {'新的未翻译文案'}):
            failures = guard.check_slint_tr_catalog()
        self.assertIn(
            "product en-US catalog missing Slint @tr msgid '新的未翻译文案'", failures)
        self.assertIn(
            "product zh-CN catalog missing Slint @tr msgid '新的未翻译文案'", failures)

    def test_production_speedtest_is_scanned_and_real_test_files_are_skipped(self):
        self.assertFalse(guard.is_test_path(Path('crates/ui/src/pages/speedtest_details.rs')))
        self.assertTrue(guard.is_test_path(Path('crates/ui/tests/headless/scene.rs')))
        self.assertTrue(guard.is_test_path(Path('crates/ui/src/scene_tests.rs')))
        self.assertTrue(guard.is_test_path(Path('crates/ui/src/scene_test_cases/part.rs')))

    def test_duplicate_keys_in_another_table_cannot_silently_shadow_shared_copy(self):
        primary, extension = Path('primary.rs'), Path('extension.rs')
        sources = {primary: '"action_save" => "Save".into(),',
                   extension: '"action_save" => "Overwrite".into(),'}
        with patch.object(guard, 'ZH_TABLES', [primary, extension]), \
                patch.object(guard, 'EN_TABLES', []), \
                patch.object(guard, 'read', side_effect=sources.__getitem__):
            failures = guard.check_duplicate_keys()
        self.assertEqual(len(failures), 1)
        self.assertIn("duplicate locale key 'action_save'", failures[0])
        self.assertIn('primary.rs:1', failures[0])
        self.assertIn('extension.rs:1', failures[0])

    def test_translation_parameter_rename_or_removal_is_rejected_but_order_is_free(self):
        chinese, english = Path('zh.rs'), Path('en.rs')
        sources = {
            chinese: '"result" => "{profile} · {count}".into(),',
            english: '"result" => "{count} for {profile}".into(),',
        }
        with patch.object(guard, 'ZH_TABLES', [chinese]), \
                patch.object(guard, 'EN_TABLES', [english]), \
                patch.object(guard, 'read', side_effect=sources.__getitem__):
            self.assertEqual(guard.check_placeholder_parity(), [])
            sources[english] = '"result" => "{total} for {profile}".into(),'
            failure = guard.check_placeholder_parity()
            self.assertEqual(len(failure), 1)
            self.assertIn("locale key 'result'", failure[0])
            self.assertIn("total", failure[0])
            sources[english] = '"result" => "Result for {profile}".into(),'
            self.assertEqual(len(guard.check_placeholder_parity()), 1)



if __name__ == '__main__':
    unittest.main()
