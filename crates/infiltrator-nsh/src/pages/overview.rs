//! The Overview page: the core lifecycle, routing intent and live rates
//! from the host's snapshot. Every fact is read where it is drawn; nothing
//! here derives a second business truth. Lifecycle, routing-intent and
//! core-control copy come from shared presentation projections.

use infiltrator_contract::android_control::{
    VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceState,
};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_capabilities::{
    CapabilityAccess, CoreOperation, ProxyControlOperation,
};
use infiltrator_contract::core_control::CoreControlProjection;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_presentation::core_control_projection::project_core_control;
use infiltrator_presentation::host_network_projection::vpn;
use infiltrator_presentation::routing_intent_projection::{
    from_surface, routing_intent_copy_key, routing_intent_status_copy,
};
use infiltrator_shared::byte_units::format_bytes;
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::lifecycle::CoreLifecycleSnapshot;
use lurker_core_contract::routing_intent::{RoutingIntent, RoutingIntentStatus};
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::core_status_projection::{failure_copy, lifecycle_copy};
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use super::runtime::entry;
use crate::components::sidebar::shortcuts;
use crate::shell::navigation_form;
use crate::store;

pub(crate) fn overview() -> NavPage {
    nav_page()
        .title(store::tr("nav_overview"))
        .header(
            view()
                .flex_row()
                .items_center()
                .p_3()
                .border_b_1()
                .border_b_color(|| theme().border)
                .child(
                    text(|| store::tr("nav_overview"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().foreground),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(
                        view()
                            .flex_col()
                            .gap_3()
                            .p_4()
                            .rounded(|| theme().radius)
                            .bg(|| theme().card)
                            .child(
                                text(|| store::read(|s| version_line(&store::locale(), s)))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(|| theme().foreground),
                            )
                            .child(
                                text(|| store::read(|s| lifecycle_line(&store::locale(), s)))
                                    .text_color(|| theme().foreground),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_2()
                                    .items_center()
                                    .child(lifecycle_actions())
                                    .child(entry()),
                            ),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap_3()
                            .p_4()
                            .rounded(|| theme().radius)
                            .bg(|| theme().card)
                            .child(
                                text(|| store::read(|s| routing_line(&store::locale(), s)))
                                    .text_color(|| theme().foreground),
                            )
                            .child(routing_actions()),
                    )
                    .child(
                        text(|| store::read(|s| rates_line(&store::locale(), s)))
                            .text_color(|| theme().muted_foreground),
                    )
                    .child(when(|| !navigation_form().has_column(), shortcuts).otherwise(view)),
            ),
        )
}

fn lifecycle_actions() -> impl IntoElement {
    let busy = signal(false);
    let projected = computed(move || store::read(|s| action_for(s, busy.get())));
    // Start and Stop may replace each other without an intervening
    // non-actionable state. Do not retain an intent from initial mount.
    button()
        .test_id("overview-lifecycle")
        .disabled(move || projected.with(|p| p.1.is_none()))
        .on_press(move || {
            if let Some(intent) = projected.get().1 {
                store::run_once(busy, intent);
            }
        })
        .px_4()
        .py_2()
        .rounded(|| theme().radius)
        .bg(move || {
            if projected.with(|p| p.1.is_none()) {
                theme().sidebar_accent
            } else {
                theme().primary
            }
        })
        .active(|s| s.opacity(0.6))
        .child(
            text(move || store::tr(projected.with(|p| p.0))).text_color(move || {
                if projected.with(|p| p.1.is_none()) {
                    theme().muted_foreground
                } else {
                    theme().primary_foreground
                }
            }),
        )
}

fn action_for(
    snapshot: Option<&SurfaceSnapshot>,
    pending: bool,
) -> (&'static str, Option<CommandIntent>) {
    if let Some(s) = snapshot.filter(|s| s.surface == SurfaceKind::NshAndroid) {
        if pending {
            return ("core_control_pending", None);
        }
        let Ok(owner) = s.vpn.android_owner() else {
            return ("core_control_unavailable_hint", None);
        };
        if owner.is_running()
            || owner.readiness == VpnOwnerReadiness::CleanupPending
            || owner.resources.iter().any(|resource| {
                matches!(resource.state, VpnOwnerResourceState::CleanupPending { .. })
            })
        {
            return ("vpn_stop", Some(CommandIntent::StopVpn));
        }
        return match &owner.vpn_state {
            VpnOwnerLifecycle::PermissionRequired
            | VpnOwnerLifecycle::Stopped
            | VpnOwnerLifecycle::Revoked
            | VpnOwnerLifecycle::Failed { .. } => ("vpn_start", Some(CommandIntent::StartVpn)),
            VpnOwnerLifecycle::Unavailable { .. } => ("core_control_unavailable_hint", None),
            _ => ("core_control_pending", None),
        };
    }
    let control = project_control(snapshot, pending);
    (control.label.key(), control.action.map(|a| a.intent()))
}

fn project_control(snapshot: Option<&SurfaceSnapshot>, pending: bool) -> CoreControlProjection {
    let Some(s) = snapshot else {
        return project_core_control(&CoreLifecycleSnapshot::default(), None, pending, None);
    };
    let capability = s.capabilities.availability(Capability::CoreLifecycle);
    project_core_control(
        &s.core.lifecycle_snapshot(),
        Some(&capability),
        pending,
        None,
    )
}

fn routing_actions() -> impl IntoElement {
    let busy = signal(false);
    let current = computed(|| store::read(|s| s.map(from_surface)));
    let can_change = computed(move || {
        !busy.get()
            && store::read(|s| {
                s.is_some_and(|s| {
                    from_surface(s).status == RoutingIntentStatus::Ready
                        && store::capability(
                            s,
                            CoreOperation::ProxyControl(ProxyControlOperation::SetRoutingIntent),
                        ) == Some(CapabilityAccess::Supported)
                })
            })
    });
    let mut row = view().flex_row().flex_wrap().gap_2();
    for intent in [
        RoutingIntent::FollowRules,
        RoutingIntent::RouteAllThroughProxy,
        RoutingIntent::BypassProxy,
    ] {
        let key = routing_intent_copy_key(&intent);
        let value = intent.clone();
        let selected = computed(move || {
            current.with(|c| {
                c.as_ref().is_some_and(|s| {
                    s.status == RoutingIntentStatus::Ready && s.current.as_ref() == Some(&value)
                })
            })
        });
        row = row.child(
            button()
                .selected(move || selected.get())
                .disabled(move || !can_change.get() || selected.get())
                .on_press(move || {
                    if can_change.get() && !selected.get() {
                        store::run_once(
                            busy,
                            CommandIntent::SetRoutingIntent {
                                intent: intent.clone(),
                            },
                        );
                    }
                })
                .rounded(|| theme().radius)
                .px_3()
                .py_2()
                .bg(move || {
                    if selected.get() {
                        theme().primary
                    } else {
                        theme().sidebar_accent
                    }
                })
                .child(text(move || store::tr(key)).text_color(move || {
                    if selected.get() {
                        theme().primary_foreground
                    } else if can_change.get() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                })),
        );
    }
    row
}

/// Lifecycle copy plus any observed failure reason. No snapshot at all
/// reads as unobserved, never as stopped: an unpublished snapshot is not
/// a stopped core.
pub(super) fn lifecycle_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return lang.text("shell_readout_unknown").into_owned();
    };
    if snapshot.surface == SurfaceKind::NshAndroid {
        let readback = vpn(&snapshot.vpn, &lang);
        return format!("{} · {}", readback.status, readback.details);
    }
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
/// titled with the shared routing key.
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
/// shared byte ladder. A missing sample isn't a measured zero.
fn rates_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let lang = Lang(locale);
    let (upload, download, connections) = match snapshot {
        Some(snapshot)
            if snapshot.pages.overview.data.is_some()
                || snapshot.core.sampled_at_epoch_ms.is_some() =>
        {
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
        _ => ("—".to_owned(), "—".to_owned(), "—".to_owned()),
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
pub(super) fn version_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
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
        .or_else(|| snapshot.core.core_version.clone())
        .or_else(|| {
            snapshot
                .core
                .identity
                .as_ref()?
                .version
                .as_ref()
                .map(|v| v.raw().to_owned())
        })
        .or_else(|| {
            let identity = snapshot.core.identity.as_ref()?;
            let rollback = &snapshot.versions.rollback;
            (identity.engine == rollback.engine_id)
                .then(|| rollback.current.clone())
                .flatten()
        });
    let detail = match version {
        Some(version) => format!("{} {version}", lang.tr("core_version")),
        None => lang.text("core_source_live_unknown_version").into_owned(),
    };
    match &snapshot.core.identity {
        Some(identity) => format!("{} · {detail}", identity.engine.as_str()),
        None => detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::core_control::CoreControlLabel;
    use infiltrator_contract::surface::HostKind;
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
    fn android_uses_owner_vpn_lifecycle_and_refuses_duplicate_transitions() {
        use infiltrator_contract::android_control::{VpnOwnerCoreReadback, VpnOwnerSnapshot};
        use infiltrator_contract::vpn::{VpnGeneration, VpnSurfaceObservation};
        let mut s = SurfaceSnapshot::unavailable(
            SurfaceKind::NshAndroid,
            HostKind::Android,
            Failure::unsupported("test"),
        );
        assert!(action_for(Some(&s), false).1.is_none());
        let mut owner = VpnOwnerSnapshot {
            owner_session_id: "local".into(),
            revision: 1,
            vpn_generation: VpnGeneration::new(1),
            vpn_state: VpnOwnerLifecycle::PermissionRequired,
            readiness: VpnOwnerReadiness::PermissionRequired,
            resources: vec![],
            foreground: false,
            mtu: None,
            route_count: 0,
            dns_servers: vec![],
            ipv6: false,
            core: VpnOwnerCoreReadback::Unavailable {
                failure_message: "not started".into(),
            },
        };
        s.vpn = VpnSurfaceObservation::from_android_owner(owner.clone());
        assert_eq!(action_for(Some(&s), false).1, Some(CommandIntent::StartVpn));
        assert!(action_for(Some(&s), true).1.is_none());
        owner.vpn_state = VpnOwnerLifecycle::Starting;
        owner.readiness = VpnOwnerReadiness::AwaitingTunnel;
        s.vpn = VpnSurfaceObservation::from_android_owner(owner.clone());
        assert!(action_for(Some(&s), false).1.is_none());
        owner.readiness = VpnOwnerReadiness::CleanupPending;
        s.vpn = VpnSurfaceObservation::from_android_owner(owner);
        assert_eq!(action_for(Some(&s), false).1, Some(CommandIntent::StopVpn));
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
        assert!(rates_line("zh-CN", Some(&snapshot)).contains('—'));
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
        let projection = project_control(None, false);
        assert_eq!(projection.action, None);
        assert_eq!(projection.label, CoreControlLabel::Unavailable);
    }
}
