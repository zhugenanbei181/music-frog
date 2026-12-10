//! The Overview page: the core lifecycle, routing intent and live rates
//! from the host's snapshot. Every fact is read where it is drawn; nothing
//! here derives a second business truth. Lifecycle, routing-intent and
//! core-control copy come from the same presentation projections the Iced
//! surface renders, resolved through an explicit locale, so a headless
//! unit test exercises the identical formatting without a reactive runtime.

use infiltrator_contract::capability::Availability;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_control::CoreControlProjection;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::core_control_projection::project_core_control;
use infiltrator_presentation::routing_intent_projection::{
    from_surface, routing_intent_status_copy,
};
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::lifecycle::CoreLifecycleSnapshot;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::core_status_projection::{failure_copy, lifecycle_copy};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::store;

pub(crate) fn overview() -> NavPage {
    let heading = store::tr("nav_overview");
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_overview"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            view()
                .flex_1()
                .gap_4()
                .p_4()
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        lifecycle_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().foreground),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        routing_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        rates_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(
                    text(move || {
                        let snapshot = store::snapshot();
                        version_line(&store::locale(), snapshot.as_ref())
                    })
                    .text_color(move || theme().muted_foreground),
                )
                .child(lifecycle_actions()),
        )
}

/// The lifecycle control, projected exactly as on Iced: an actionable
/// button while the shared projection offers an action, otherwise the
/// projection's label as plain text (pending, starting, unavailable...).
/// The button follows the snapshot's lifecycle, so a press that races the
/// host still reads the owner's answer on the next publish.
fn lifecycle_actions() -> impl IntoElement {
    let label = computed(move || {
        let snapshot = store::snapshot();
        let locale = store::locale();
        let key = core_control_projection(snapshot.as_ref()).label.key();
        Lang(&locale).tr(key).into_owned()
    });
    let action = computed(move || {
        let snapshot = store::snapshot();
        core_control_projection(snapshot.as_ref())
            .action
            .map(|action| action.intent())
    });
    when(
        move || action.get().is_some(),
        move || action_button(label.get(), action.get().unwrap()),
    )
    .otherwise(move || text(move || label.get()).text_color(move || theme().muted_foreground))
}

/// The shared core-control projection over one snapshot, mirroring the
/// Iced surface's composition: the CoreLifecycle capability's recorded
/// availability, or unavailable when no snapshot or entry was observed.
/// No request-pending flag is held here; an in-flight transition already
/// reads Starting/Stopping from the lifecycle itself.
fn core_control_projection(snapshot: Option<&SurfaceSnapshot>) -> CoreControlProjection {
    let Some(snapshot) = snapshot else {
        return project_core_control(&CoreLifecycleSnapshot::default(), None, false, None);
    };
    let availability = snapshot
        .capabilities
        .entries
        .iter()
        .find(|entry| entry.capability == Capability::CoreLifecycle)
        .map(|entry| entry.availability.clone())
        .unwrap_or_else(|| Availability::Unavailable {
            reason: "core lifecycle capability has not been composed".to_owned(),
        });
    project_core_control(
        &snapshot.core.lifecycle_snapshot(),
        Some(&availability),
        false,
        None,
    )
}

fn action_button(label: String, intent: CommandIntent) -> impl IntoElement {
    button()
        .on_press(move || {
            let intent = intent.clone();
            spawn(async move {
                if let Err(error) = store::dispatch(intent).await {
                    log::warn!("nsh overview: dispatch failed: {error}");
                }
            });
        })
        .self_start()
        .px_4()
        .py_2()
        .rounded(move || theme().radius)
        .bg(move || theme().primary)
        .active(|s| s.opacity(0.6))
        .child(text(label).text_color(move || theme().primary_foreground))
}

/// Lifecycle copy plus any observed failure reason. No snapshot at all
/// reads as unobserved, never as stopped: an unpublished snapshot is not
/// a stopped core.
fn lifecycle_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let lifecycle = &snapshot.core.lifecycle;
    let state = lifecycle_copy(lifecycle, &lang);
    let reason = failure_copy(
        lifecycle,
        snapshot
            .core
            .failure
            .as_ref()
            .map(|failure| failure.message.as_str()),
        &lang,
    );
    if reason.is_empty() {
        state
    } else {
        format!("{state}: {reason}")
    }
}

/// Routing-intent copy through the shared projection over the snapshot,
/// titled with the same key the Iced segment heads itself with.
fn routing_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let title = lang.tr("overview_routing_intent_title");
    let Some(snapshot) = snapshot else {
        return format!("{title} · {}", lang.text("shell_readout_unknown"));
    };
    let status = routing_intent_status_copy(&from_surface(snapshot), &lang);
    format!("{title} · {status}")
}

/// Upload/download rates and the connection count, formatted with the
/// shared byte ladder. Unobserved values draw the same dash the Iced
/// stats grid draws, never a fabricated zero.
fn rates_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let (upload, download, connections) = match snapshot {
        None => ("—".to_owned(), "—".to_owned(), "—".to_owned()),
        Some(snapshot) => {
            let (up, down, conns) = snapshot
                .pages
                .overview
                .data
                .as_ref()
                .map(|page| (page.upload_bps, page.download_bps, page.active_connections))
                .unwrap_or_else(|| {
                    (
                        snapshot.core.upload_bps,
                        snapshot.core.download_bps,
                        snapshot.core.active_connections,
                    )
                });
            (
                format!("{}/s", format_bytes(up.max(0.0) as u64)),
                format!("{}/s", format_bytes(down.max(0.0) as u64)),
                conns.to_string(),
            )
        }
    };
    format!(
        "{} {upload} · {} {download} · {} {connections}",
        lang.tr("overview_upload"),
        lang.tr("overview_download"),
        lang.tr("overview_connections"),
    )
}

/// The observed core version. A snapshot that observed no version says
/// so through the shared source copy; no snapshot at all is unobserved.
fn version_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    let version = snapshot
        .pages
        .overview
        .data
        .as_ref()
        .and_then(|page| page.core_version.clone())
        .or_else(|| snapshot.core.core_version.clone());
    match version {
        Some(version) => format!("{} {version}", lang.tr("core_version")),
        None => lang.text("core_source_live_unknown_version").into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::core_control::CoreControlLabel;
    use infiltrator_contract::surface::HostKind;
    use infiltrator_contract::surface::SurfaceKind;
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::lifecycle::CoreLifecycle;

    fn unavailable_snapshot() -> SurfaceSnapshot {
        SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        )
    }

    #[test]
    fn an_unobserved_snapshot_reads_as_unobserved_not_as_stopped() {
        let lang = Lang("zh-CN");
        let line = lifecycle_line("zh-CN", None);
        assert_eq!(line, lang.text("shell_readout_unknown"));
        assert_ne!(
            line,
            lang.tr("status_stopped"),
            "no snapshot must never claim the core is stopped"
        );
        assert_eq!(
            routing_line("zh-CN", None),
            format!(
                "{} · {}",
                lang.tr("overview_routing_intent_title"),
                lang.text("shell_readout_unknown")
            )
        );
        assert!(rates_line("zh-CN", None).contains('—'));
        assert_eq!(
            version_line("zh-CN", None),
            lang.text("shell_readout_unknown")
        );
    }

    #[test]
    fn an_unavailable_snapshot_keeps_its_observed_stopped_fact() {
        let mut snapshot = unavailable_snapshot();
        snapshot.core.lifecycle = CoreLifecycle::Stopped;
        snapshot.core.failure = None;
        let lang = Lang("zh-CN");
        assert_eq!(
            lifecycle_line("zh-CN", Some(&snapshot)),
            lang.tr("status_stopped")
        );
        assert!(
            routing_line("zh-CN", Some(&snapshot)).ends_with(&*lang.text("shell_readout_unknown"))
        );
        assert_eq!(
            version_line("zh-CN", Some(&snapshot)),
            lang.text("core_source_live_unknown_version")
        );
    }

    #[test]
    fn without_a_snapshot_the_control_is_unavailable_not_startable() {
        let projection = core_control_projection(None);
        assert_eq!(projection.action, None);
        assert_eq!(projection.label, CoreControlLabel::Unavailable);
    }
}
