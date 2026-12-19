//! The catalog fold and the search field. Search only narrows what is
//! rendered: the summary, current profile, and reorder bounds are owner facts.
use super::{Row, profile_failure_message};
use crate::components::field::styled_input;
use crate::store;
use infiltrator_contract::surface_snapshot::{ProfilesPageSnapshot, SurfaceSnapshot};
use infiltrator_presentation::profile_metadata_projection::active_name;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::{TextCatalog, interpolate};
use nsh_base::{button, theme};
use nsh_core::prelude::*;

/// A missing or failed read is not an empty list; do not offer mutations
/// against stray data if a host stops authoritatively publishing the page.
pub(super) fn observed(snapshot: &SurfaceSnapshot) -> Option<&ProfilesPageSnapshot> {
    let page = &snapshot.pages.profiles;
    match page.status {
        PageStatus::Ready | PageStatus::Empty => page.data.as_ref(),
        _ => None,
    }
}

pub(super) fn summary_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let unknown = || lang.text("shell_readout_unknown").into_owned();
    let Some(snapshot) = snapshot else {
        return unknown();
    };
    if let Some(data) = observed(snapshot) {
        let active = data
            .profiles
            .iter()
            .find(|profile| profile.is_active)
            .map(|profile| profile.name.as_str());
        return interpolate(
            lang.text("profiles_catalog_summary").as_ref(),
            &[
                ("count", &data.profiles.len().to_string()),
                ("active", &active_name(active, &lang)),
            ],
        );
    }

    let (label, failure) = match &snapshot.pages.profiles.status {
        PageStatus::Loading => return lang.text("surface_loading").into_owned(),
        PageStatus::Failed { failure } => ("surface_read_failed", failure),
        PageStatus::Unavailable { failure } => ("surface_host_unavailable", failure),
        _ => return unknown(),
    };
    interpolate(
        lang.text(label).as_ref(),
        &[("message", &profile_failure_message(failure, &lang))],
    )
}

pub(super) fn search(query: Signal<String>) -> impl IntoElement {
    let field = element_ref();
    let has_profiles = move || {
        store::read(|snapshot| {
            snapshot
                .and_then(observed)
                .is_some_and(|page| !page.profiles.is_empty())
        })
    };
    when(has_profiles, move || {
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                styled_input()
                    .test_id("profiles-search")
                    .element_ref(&field)
                    .label(move || store::tr("profiles_catalog_search"))
                    .value(move || query.get())
                    .on_change(move |value: &str| query.set(value.to_owned()))
                    .placeholder(move || store::tr("profiles_catalog_search"))
                    // Use the same adaptive foreground and card background
                    // for the prompt and the value instead of the faint fallback.
                    .style_with(|style| style.placeholder_color(|| theme().card_foreground))
                    .bg(move || theme().card)
                    .text_color(move || theme().card_foreground)
                    .border_1()
                    .border_color(move || theme().border)
                    .rounded(move || theme().radius)
                    .min_w(px(0.0))
                    .flex_1()
                    .px_3()
                    .py_2(),
            )
            .child(
                when(
                    move || query.with(|s| !s.is_empty()),
                    move || {
                        button()
                            .test_id("profiles-search-clear")
                            .on_press(move || {
                                query.set(String::new());
                                field.focus();
                            })
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .px_3()
                            .py_2()
                            .child(
                                text(move || store::tr("profiles_catalog_search_clear"))
                                    .text_color(move || theme().foreground),
                            )
                    },
                )
                .otherwise(view),
            )
    })
    .otherwise(view)
}

pub(super) fn search_feedback(query: Signal<String>, rows: Memo<Vec<Row>>) -> impl IntoElement {
    let caption = computed(move || {
        let total =
            store::read(|snapshot| snapshot.and_then(observed).map(|page| page.profiles.len()))?;
        if total == 0 {
            return Some(store::tr("profile_empty"));
        }
        if query.with(|s| s.trim().is_empty()) {
            return None;
        }
        let matching = rows.with(Vec::len);
        Some(if matching == 0 {
            store::tr("profiles_no_match")
        } else {
            interpolate(
                &store::tr("profiles_catalog_matches"),
                &[
                    ("matched", &matching.to_string()),
                    ("total", &total.to_string()),
                ],
            )
        })
    });
    when(
        move || caption.with(Option::is_some),
        move || {
            text(move || caption.get().unwrap_or_default())
                .test_id("profiles-catalog-results")
                .text_color(move || theme().foreground)
        },
    )
    .otherwise(view)
}
