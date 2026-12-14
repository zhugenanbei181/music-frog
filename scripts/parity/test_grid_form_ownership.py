"""SPACEUTIL-025: a grid's density must not be inferred from a sidebar."""
import re
from pathlib import Path
import unittest

CRATES = Path(__file__).resolve().parents[2] / "crates"
ICED = CRATES / "infiltrator-iced/src/view"
BEVY = CRATES / "infiltrator-bevy-ui/src/pages"


def native_owner_violations(proxy: str, profiles: str, bevy: str) -> list[str]:
    """Slint and Bevy's proxy rule also have dedicated structure guards."""
    def body(source, name):
        code = re.sub(r"//[^\n]*", "", source)
        block = code.partition("fn " + name + "(")[2].partition("\n}")[0]
        return "".join(block.split())

    diagnostics = []
    proxy_body = body(proxy, "proxy_node_grid_columns")
    if ("letform=ifstate.runtime.proxies_model.layout()==OutboundLayout::CompactList"
            "{ProxyGridForm::Stacked}else{ProxyGridForm::of_tier(tier)};"
            "letcolumns=proxy_node_columns(form,tier.page_body_width_px(" not in proxy_body):
        diagnostics.append("Iced proxy form must honor CompactList then use the contract")
    if "profile_columns(ProfileGridForm::of_tier(tier),tier.page_body_width_px(" not in body(
            profiles, "profile_grid_geometry"):
        diagnostics.append("Iced profiles must use the contract form")
    bevy_body = body(bevy, "profile_grid_geometry")
    if ("letform=ProfileGridForm::of_tier(tier);" not in bevy_body
            or "profile_columns(form,page_body_width_px,gap_px)" not in bevy_body):
        diagnostics.append("Bevy profiles must use the contract form")
    return diagnostics


class FormOwnership(unittest.TestCase):
    def setUp(self):
        self.sources = [p.read_text(encoding="utf-8") for p in (
            ICED / "proxies/node_cards.rs", ICED / "profiles/list.rs", BEVY / "profiles.rs")]

    def test_each_native_path_uses_the_owner(self):
        self.assertEqual(native_owner_violations(*self.sources), [])

    def test_surface_local_tier_shortcut_is_rejected(self):
        for i, source in enumerate(self.sources):
            with self.subTest(index=i):
                altered = self.sources.copy()
                altered[i] = source.replace("::of_tier(tier)", "::Desktop")
                self.assertNotEqual(source, altered[i])
                self.assertEqual(len(native_owner_violations(*altered)), 1)

    def test_explicit_compact_preference_must_remain(self):
        self.sources[0] = self.sources[0].replace("OutboundLayout::CompactList", "OutboundLayout::Grid")
        self.assertEqual(len(native_owner_violations(*self.sources)), 1)
