"""Both current surfaces must respect the owner's explicit layout preference.

This is a boundary check; it does not claim NSH renders a particular grid.
"""
import re
import unittest
from pathlib import Path

CRATES = Path(__file__).resolve().parents[2] / "crates"


def violations(native: str, slint: str, theme: str, cards: str, fence: str) -> list[str]:
    def code(text):
        return "".join(re.sub(r"//[^\n]*", "", text).split())

    def body(source, name):
        return code(source.partition(f"fn {name}(")[2].partition("\n}")[0])

    issues = []
    intent = body(native, "layout_intent")
    request = body(native, "preference_intent")
    observation = body(fence, "observed_preferences")
    # The layout control shares the scoped Ready-only adapter and revision
    # fence; the typed read of that adapter must not bypass either check.
    if not all(expected in text for text, expected in (
            (intent, "letpreferences=observed_preferences(snapshot)?;"),
            (intent, "preferences.layout==OutboundLayout::Grid{OutboundLayout::CompactList}"),
            (intent, "else{OutboundLayout::Grid}"),
            (intent, "preference_intent(snapshot,OutboundUiPreferenceIntent::SetLayout(next))"),
            (request, "letpreferences=observed_preferences(snapshot)?;"),
            (request, "OutboundUiPreferenceRequest::new(preferences.revision(),intent).ok()?"),
            (request, "Some(CommandIntent::ApplyOutboundUiPreference{request})"),
            (observation, "letpage=&snapshot.outbound_ui_preferences;"),
            (observation, "letscope=snapshot.core.scope()?;"),
            (observation, "letpreferences=page.data.as_ref()?;"),
            (observation, "(matches!(page.status,PageStatus::Ready)&&preferences.scope()==&scope)"
                          ".then_some(preferences)"))):
        issues.append("NSH must submit a typed change against the published layout")
    if ("snapshot.outbound_ui_preferences.data.is_some()&&model.layout()==OutboundLayout::CompactList"
            not in code(slint) or ".set_proxy_compact_list(compact_list)" not in code(slint)):
        issues.append("Slint must only project the owner's observed override")
    if ("root.proxy-compact-list?ProxyGridForm.stacked:ViewportLadder.proxy_grid_form(root.viewport-tier)"
            not in code(theme)):
        issues.append("Slint must prefer the explicit compact form over its viewport ladder")
    if "ViewportLadder.profile_columns(LumenTheme.profile-grid-form,self.width," not in code(cards):
        issues.append("profile columns must derive from the contracted form and page body width")
    return issues


class FormOwnership(unittest.TestCase):
    def setUp(self):
        self.sources = [(CRATES / name).read_text(encoding="utf-8") for name in (
            "infiltrator-nsh/src/pages/proxies.rs",
            "infiltrator-slint/src/lumen_projection/collections/proxies.rs",
            "infiltrator-slint/ui/components/theme.slint",
            "infiltrator-slint/ui/pages/page_profiles.slint",
            "infiltrator-nsh/src/pages/proxies_fence.rs",
        )]

    def test_each_live_product_uses_the_owner(self):
        self.assertEqual(violations(*self.sources), [])

    def test_a_local_override_is_rejected(self):
        for i, token in enumerate(("SetLayout", "set_proxy_compact_list",
                                   "ViewportLadder.proxy_grid_form", "ViewportLadder.profile_columns")):
            with self.subTest(token=token):
                sources = self.sources.copy()
                sources[i] = sources[i].replace(token, "local_override")
                self.assertEqual(len(violations(*sources)), 1)

    def test_explicit_compact_preference_must_remain(self):
        for i in (0, 1):
            altered = self.sources.copy()
            altered[i] = altered[i].replace("OutboundLayout::CompactList", "OutboundLayout::Grid")
            self.assertEqual(len(violations(*altered)), 1)


    def test_nsh_cannot_use_an_unobserved_or_stale_preference(self):
        for source, token, substitute in (
                (0, "observed_preferences(snapshot)?",
                    "snapshot.outbound_ui_preferences.data.as_ref()?"),
                (0, "preferences.revision()", "SnapshotRevision::new(0)"),
                (4, "PageStatus::Ready", "PageStatus::Loading"),
                (4, "preferences.scope() == &scope", "true")):
            with self.subTest(token=token):
                altered = self.sources.copy()
                self.assertIn(token, altered[source])
                altered[source] = altered[source].replace(token, substitute)
                self.assertEqual(violations(*altered), [
                    "NSH must submit a typed change against the published layout",
                ])
