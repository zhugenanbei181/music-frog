//! The Connections header counters: active count and cumulative
//! upload/download as metric cards over the observed snapshot totals.

use super::FeedPhase;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::store;
use infiltrator_contract::design_resources::{IconSemantic, TextRole};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::Lang;
use lurker_core_contract::page::PageStatus;
use lurker_ui_presentation::copy::TextCatalog;
use nsh_base::theme;
use nsh_core::prelude::*;

/// The header counters as display facts: formatted once from the observed
/// snapshot (or frozen at the pause press), so the cards never re-derive
/// byte ladders or counts from prose. `failure` is non-empty only while the
/// owner's page reports a failed read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HeaderFacts {
    pub(super) active: String,
    pub(super) upload: String,
    pub(super) download: String,
    pub(super) failure: String,
}

/// The header counters from the snapshot totals: the active count and the
/// cumulative upload/download on the shared byte ladder. An unobserved page
/// reads as the unknown marker; a failed read also carries its message.
pub(super) fn header_facts(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> HeaderFacts {
    let lang = Lang(locale);
    let unknown = lang.text("shell_readout_unknown").into_owned();
    let Some(snapshot) = snapshot else {
        return HeaderFacts {
            active: unknown.clone(),
            upload: unknown.clone(),
            download: unknown,
            failure: String::new(),
        };
    };
    let page = &snapshot.pages.connections;
    let Some(data) = page.data.as_ref() else {
        let failure = match &page.status {
            PageStatus::Failed { failure } => format!("{}: {}", unknown, failure.message),
            _ => String::new(),
        };
        return HeaderFacts {
            active: unknown.clone(),
            upload: unknown.clone(),
            download: unknown,
            failure,
        };
    };
    HeaderFacts {
        active: data.total_connections.to_string(),
        upload: format_bytes(data.total_upload_bytes),
        download: format_bytes(data.total_download_bytes),
        failure: String::new(),
    }
}

/// The three header counters as metric cards, frozen while the feed is
/// paused; a failed read adds one destructive caption under the cards.
pub(super) fn header_cards(phase: Signal<FeedPhase>) -> impl IntoElement {
    view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(ui_widgets::metric_card(
                    IconSemantic::Network,
                    Tone::Accent,
                    "connections_header_active",
                    move || match phase.get() {
                        FeedPhase::Paused { header, .. } => header.active.clone(),
                        FeedPhase::Live => {
                            header_facts(&store::locale(), store::snapshot().as_ref()).active
                        }
                    },
                ))
                .child(ui_widgets::metric_card(
                    IconSemantic::ArrowUp,
                    Tone::Warning,
                    "overview_upload",
                    move || match phase.get() {
                        FeedPhase::Paused { header, .. } => header.upload.clone(),
                        FeedPhase::Live => {
                            header_facts(&store::locale(), store::snapshot().as_ref()).upload
                        }
                    },
                ))
                .child(ui_widgets::metric_card(
                    IconSemantic::ArrowDown,
                    Tone::Success,
                    "overview_download",
                    move || match phase.get() {
                        FeedPhase::Paused { header, .. } => header.download.clone(),
                        FeedPhase::Live => {
                            header_facts(&store::locale(), store::snapshot().as_ref()).download
                        }
                    },
                )),
        )
        .child(
            when(
                move || {
                    !match phase.get() {
                        FeedPhase::Paused { header, .. } => header.failure.clone(),
                        FeedPhase::Live => {
                            header_facts(&store::locale(), store::snapshot().as_ref()).failure
                        }
                    }
                    .is_empty()
                },
                move || {
                    text(move || match phase.get() {
                        FeedPhase::Paused { header, .. } => header.failure.clone(),
                        FeedPhase::Live => {
                            header_facts(&store::locale(), store::snapshot().as_ref()).failure
                        }
                    })
                    .text_size(ui::role_size(TextRole::Caption))
                    .text_color(move || theme().destructive)
                },
            )
            .otherwise(view),
        )
}
