//! The folded-destination index of the Settings page.
//!
//! The destinations come from the shared navigation registry; each row only
//! maps a route to its canonical icon and subtitle key.

use super::super::runtime::entry;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::{nav, route::Route, store};
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::shell_navigation::pages_folded_under;
use nsh_base::{button, theme};
use nsh_core::prelude::*;

pub(super) fn index_links() -> impl IntoElement {
    let mut links = view().flex_col().gap(px(2.0)).child(entry());
    for IndexRow { label_key, route } in index_rows() {
        let opener = element_ref();
        let (icon, tone, sub_key) = route_meta(route);
        links = links.child(ui_widgets::hairline()).child(
            button()
                .test_id(&format!("settings-link-{label_key}"))
                .element_ref(&opener)
                .on_press(move || {
                    nav::push_from(route, opener);
                })
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_2()
                .py(px(10.0))
                .rounded(|| theme().radius)
                .focus_visible(|style| {
                    style
                        .bg(|| theme().sidebar_accent)
                        .ring(px(2.0))
                        .ring_color(|| theme().ring)
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(ui_widgets::icon_tile(icon, tone, 34.0))
                        .child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    text(move || store::tr(label_key))
                                        .text_size(ui::role_size(TextRole::Body))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(|| theme().foreground),
                                )
                                .child(
                                    text(move || store::tr(sub_key))
                                        .text_size(ui::role_size(TextRole::Caption))
                                        .text_color(|| theme().muted_foreground),
                                ),
                        ),
                )
                .child(ui_widgets::icon_svg(
                    IconSemantic::ChevronRight,
                    16.0,
                    || theme().muted_foreground,
                )),
        );
    }
    links
}

fn route_meta(route: Route) -> (IconSemantic, Tone, &'static str) {
    match route {
        Route::Dns => (IconSemantic::Globe, Tone::Accent, "settings_sub_dns"),
        Route::Doctor => (IconSemantic::Activity, Tone::Success, "settings_sub_doctor"),
        Route::AppRouting => (
            IconSemantic::Network,
            Tone::Warning,
            "settings_sub_app_routing",
        ),
        Route::Sync => (IconSemantic::Refresh, Tone::Accent, "settings_sub_sync"),
        Route::Tools => (IconSemantic::Code2, Tone::Warning, "settings_sub_tools"),
        Route::About => (IconSemantic::Shield, Tone::Neutral, "settings_sub_about"),
        Route::Disclaimer => (
            IconSemantic::FileText,
            Tone::Neutral,
            "settings_sub_disclaimer",
        ),
        Route::Licenses => (
            IconSemantic::ListChecks,
            Tone::Neutral,
            "settings_sub_licenses",
        ),
        Route::Runtime => (IconSemantic::Server, Tone::Accent, "settings_sub_runtime"),
        _ => (
            IconSemantic::Settings,
            Tone::Neutral,
            "settings_sub_default",
        ),
    }
}

/// One entry in the folded-destination index below the switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IndexRow {
    pub(super) label_key: &'static str,
    pub(super) route: Route,
}

/// The folded destinations Settings indexes, in registry order.
/// These are the pages the sidebar folds under Settings; each label
/// key comes from the shared navigation owner for that route.
pub(super) fn index_rows() -> Vec<IndexRow> {
    pages_folded_under(ShellPage::Settings)
        .into_iter()
        .map(|page| IndexRow {
            label_key: page.title_key(),
            route: Route::from_shell_page(page),
        })
        .collect()
}
