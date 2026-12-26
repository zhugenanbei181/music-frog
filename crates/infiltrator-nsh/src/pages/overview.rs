//! The Overview page: the core lifecycle, routing intent and live rates
//! from the host's snapshot. Every fact is read where it is drawn; nothing
//! here derives a second business truth. Lifecycle, routing-intent and
//! core-control copy come from shared presentation projections.

use infiltrator_contract::android_control::{
    VpnOwnerLifecycle, VpnOwnerReadiness, VpnOwnerResourceState,
};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_control::CoreControlProjection;
use infiltrator_contract::design_resources::TextRole;
use infiltrator_contract::reconnect_mask::ReconnectMaskStatus;
use infiltrator_contract::snapshot::{CoreWatchdogSnapshot, CoreWatchdogState};
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_contract::surface_snapshot::{PageId, SurfaceSnapshot};
use infiltrator_presentation::core_control_projection::project_core_control;
use infiltrator_presentation::doctor_projection::watchdog_status_text;
use infiltrator_presentation::host_network_projection::vpn;
use infiltrator_presentation::routing_intent_projection::routing_intent_status_copy;
use infiltrator_presentation::shell_readout::{count_copy, rate_status};
use infiltrator_shared::locales::{Lang, Localizer};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::lifecycle::{CoreLifecycle, CoreLifecycleSnapshot};
use lurker_core_contract::page::SurfaceOrigin;
use lurker_core_contract::routing_intent::RoutingIntentSnapshot;
use lurker_ui_presentation::copy::TextCatalog;
use lurker_ui_presentation::core_status_projection::{failure_copy, lifecycle_copy};
use nsh_base::{nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use super::runtime::compact_entry;
use crate::components::sidebar::shortcuts;
use crate::components::ui::{self, Tone};
use crate::components::ui_widgets;
use crate::shell::navigation_form;
use crate::store;

#[path = "overview_cards.rs"]
mod cards;
#[path = "overview_dashboard.rs"]
mod dashboard;
#[path = "overview_lifecycle.rs"]
mod lifecycle;
#[path = "routing_intent.rs"]
mod routing_intent;

pub(crate) fn overview() -> NavPage {
    nav_page().title(store::tr("nav_overview")).child(
        scroll().flex_1().child(
            view()
                .flex_col()
                .gap_3()
                .p(ui::page_padding())
                .child(
                    ui::surface_card()
                        .test_id("overview-lifecycle-readout")
                        .gap_2()
                        .p_3()
                        .child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .max_w(relative(1.0))
                                        .min_w(px(0.0))
                                        .gap_2()
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .px_2()
                                                .py(px(3.0))
                                                .rounded(px(999.0))
                                                .bg(|| ui::tint(lifecycle_tone()))
                                                .border_1()
                                                .border_color(|| ui::tone_border(lifecycle_tone()))
                                                .child(ui::status_dot(lifecycle_tone))
                                                .child(
                                                    text(|| {
                                                        store::read(|s| {
                                                            lifecycle_line(&store::locale(), s)
                                                        })
                                                    })
                                                    .text_size(ui::role_size(TextRole::Micro))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(|| ui::tone_ink(lifecycle_tone())),
                                                ),
                                        )
                                        .child(version_readout())
                                        .child(compact_entry()),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_3()
                                        .child(lifecycle::controls())
                                        .child(ui_widgets::mascot_emblem(60.0)),
                                ),
                        )
                        .child(lifecycle_details())
                        .child(reconnect_status())
                        .child(dashboard::hero_facts()),
                )
                .child(routing_intent::card())
                .child(cards::band())
                .child(when(|| !navigation_form().has_column(), shortcuts).otherwise(view)),
        ),
    )
}

fn lifecycle_tone() -> Tone {
    store::read(|s| match s.map(|s| &s.core.lifecycle) {
        Some(CoreLifecycle::Ready | CoreLifecycle::Running) => Tone::Success,
        Some(CoreLifecycle::Starting | CoreLifecycle::Stopping) => Tone::Warning,
        Some(CoreLifecycle::Failed) => Tone::Danger,
        Some(CoreLifecycle::Stopped) | None => Tone::Neutral,
    })
}

fn reconnect_status() -> impl IntoElement {
    let copy = computed(|| {
        store::read(|s| {
            reconnecting_watchdog(s)
                .map(|watchdog| watchdog_status_text(watchdog, &Lang(&store::locale())))
        })
    });
    when(
        move || copy.with(Option::is_some),
        move || {
            text(move || copy.get().unwrap_or_default())
                .test_id("overview-reconnect-status")
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(|| theme().foreground)
        },
    )
}

fn reconnecting_watchdog(snapshot: Option<&SurfaceSnapshot>) -> Option<&CoreWatchdogSnapshot> {
    let snapshot = snapshot?;
    let core = &snapshot.core;
    let watchdog = &core.watchdog;
    let mask = &snapshot.reconnect_mask;
    let session = core.session_token.filter(|session| session.is_valid())?;
    // Android renders its own VPN owner; do not carry a previous Core
    // session's watchdog into a new activation or echo demo/mask-only data.
    if snapshot.surface != SurfaceKind::NshDesktop
        || snapshot.origin != SurfaceOrigin::Live
        || core.identity.is_none()
        || watchdog.session_token != Some(session)
        || mask.status != ReconnectMaskStatus::Reconnecting
    {
        return None;
    }
    let (attempt, delay) = match (&core.lifecycle, &watchdog.state) {
        (
            CoreLifecycle::Failed,
            CoreWatchdogState::Waiting {
                attempt,
                retry_in_ms,
            },
        ) => (*attempt, *retry_in_ms),
        (
            CoreLifecycle::Failed | CoreLifecycle::Starting,
            CoreWatchdogState::Restarting { attempt },
        ) => (*attempt, 0), // The owner's restart mask uses zero as a sentinel.
        _ => return None,
    };
    (mask.attempt == Some(attempt) && mask.retry_in_ms == Some(delay)).then_some(watchdog)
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
            return ("vpn_stop", Some(CommandIntent::StopProxy));
        }
        return match &owner.vpn_state {
            VpnOwnerLifecycle::PermissionRequired
            | VpnOwnerLifecycle::Stopped
            | VpnOwnerLifecycle::Revoked
            | VpnOwnerLifecycle::Failed { .. } => ("proxy_start", Some(CommandIntent::StartProxy)),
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

/// The observed lifecycle as two independent facts: the state word the
/// status pill shows, and the details that belong beside it. No snapshot at
/// all reads as unobserved, never as stopped: an unpublished snapshot is not
/// a stopped core.
struct LifecycleFacts {
    state: String,
    detail: Option<String>,
}

fn lifecycle_facts(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> LifecycleFacts {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return LifecycleFacts {
            state: lang.text("shell_readout_unknown").into_owned(),
            detail: None,
        };
    };
    if snapshot.surface == SurfaceKind::NshAndroid {
        let readback = vpn(&snapshot.vpn, &lang);
        return LifecycleFacts {
            state: readback.status,
            detail: (!readback.details.is_empty()).then_some(readback.details),
        };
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
        LifecycleFacts {
            state,
            detail: None,
        }
    } else {
        LifecycleFacts {
            state: format!("{state}: {reason}"),
            detail: None,
        }
    }
}

/// The lifecycle state word alone: the pill's fact and the Runtime row's.
pub(super) fn lifecycle_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    lifecycle_facts(locale, snapshot).state
}

/// The Android VPN readback's details, rendered beside the pill as its own
/// text node instead of being glued onto the status word.
fn lifecycle_details() -> impl IntoElement {
    when(
        || store::read(|s| lifecycle_facts(&store::locale(), s).detail.is_some()),
        || {
            text(|| {
                store::read(|s| {
                    lifecycle_facts(&store::locale(), s)
                        .detail
                        .unwrap_or_default()
                })
            })
            .text_size(ui::role_size(TextRole::Micro))
            .text_color(|| theme().muted_foreground)
        },
    )
}

/// The observed core version as two independent facts: the engine that
/// answered and the version detail.
#[derive(Clone, Debug, PartialEq, Eq)]
struct VersionFacts {
    engine: Option<String>,
    detail: String,
}

fn observed_version(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> VersionFacts {
    let lang = Lang(locale);
    let Some(snapshot) = snapshot else {
        return VersionFacts {
            engine: None,
            detail: lang.text("shell_readout_unknown").into_owned(),
        };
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
    VersionFacts {
        engine: snapshot
            .core
            .identity
            .as_ref()
            .map(|identity| identity.engine.as_str().to_owned()),
        detail,
    }
}

/// The engine and the version as separate text nodes in the header.
fn version_readout() -> impl IntoElement {
    let facts = computed(|| store::read(|s| observed_version(&store::locale(), s)));
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            when(
                move || facts.with(|f| f.engine.is_some()),
                move || {
                    text(move || facts.with(|f| f.engine.clone().unwrap_or_default()))
                        .text_size(ui::role_size(TextRole::Micro))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(|| theme().muted_foreground)
                },
            )
            .otherwise(view),
        )
        .child(
            text(move || facts.with(|f| f.detail.clone()))
                .text_size(ui::role_size(TextRole::Caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(|| theme().muted_foreground),
        )
}

/// The Runtime facts grid has one detail field per row; the engine and the
/// version keep their own lines inside it.
pub(super) fn version_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> String {
    let facts = observed_version(locale, snapshot);
    match facts.engine {
        Some(engine) => format!("{engine}\n{}", facts.detail),
        None => facts.detail,
    }
}

/// The routing readback's status as one fact; the card's target icon and
/// segmented choices already name the mode.
fn routing_line(locale: &str, readback: &RoutingIntentSnapshot) -> String {
    routing_intent_status_copy(readback, &Lang(locale))
}

/// The three live readouts' labels, resolved from the shared copy owner.
/// The traffic card's own series carry the upload/download figures, so this
/// line shows only the connection count: one fact, one home.
pub(crate) fn traffic_labels(locale: &str) -> TrafficLabels {
    let lang = Lang(locale);
    TrafficLabels {
        upload: lang.tr("overview_upload").into_owned(),
        download: lang.tr("overview_download").into_owned(),
        connections: lang.tr("overview_connections").into_owned(),
    }
}

/// The shared labels for the dashboard's live readouts.
pub(crate) struct TrafficLabels {
    pub(crate) upload: String,
    pub(crate) download: String,
    pub(crate) connections: String,
}

/// The live traffic readout's facts: the connection count and, when the
/// rate observation failed, that failure as its own field. The upload and
/// download rates live on the traffic card's own series, so this readout
/// never repeats them: one fact, one home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RatesReadout {
    pub(crate) connections: String,
    pub(crate) failure: Option<String>,
}

fn rates_line(locale: &str, snapshot: Option<&SurfaceSnapshot>) -> RatesReadout {
    let lang = Lang(locale);
    // OverviewPageSnapshot is available even before sampling. Its
    // default numbers aren't measurements; the shell observation is.
    let live = snapshot
        .filter(|s| {
            s.shell_readout.generation == s.core.generation
                && s.shell_readout.session_token == s.core.session_token
        })
        .map(|s| &s.shell_readout);
    let connections = live
        .filter(|s| s.connections.value().is_some())
        .map_or_else(|| "—".into(), |s| count_copy(s, PageId::Connections, &lang));
    RatesReadout {
        connections: format!("{} {connections}", traffic_labels(locale).connections),
        failure: live
            .map(|s| rate_status(s, &lang))
            .filter(|failure| !failure.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::core_control::CoreControlLabel;
    use infiltrator_contract::surface::HostKind;
    use lurker_core_contract::error::Failure;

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
        assert_eq!(
            action_for(Some(&s), false).1,
            Some(CommandIntent::StartProxy)
        );
        assert!(action_for(Some(&s), true).1.is_none());
        owner.vpn_state = VpnOwnerLifecycle::Starting;
        owner.readiness = VpnOwnerReadiness::AwaitingTunnel;
        s.vpn = VpnSurfaceObservation::from_android_owner(owner.clone());
        assert!(action_for(Some(&s), false).1.is_none());
        owner.readiness = VpnOwnerReadiness::CleanupPending;
        s.vpn = VpnSurfaceObservation::from_android_owner(owner);
        assert_eq!(
            action_for(Some(&s), false).1,
            Some(CommandIntent::StopProxy)
        );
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
            routing_intent::observed_line("zh-CN", None),
            lang.text("shell_readout_unknown")
        );
        assert!(rates_line("zh-CN", None).connections.contains('—'));
        assert_eq!(rates_line("zh-CN", None).failure, None);
        assert_eq!(
            version_line("zh-CN", None),
            lang.text("shell_readout_unknown")
        );
    }

    #[test]
    fn an_unavailable_snapshot_keeps_its_observed_stopped_fact() {
        let mut snapshot = unavailable_snapshot();
        assert!(
            rates_line("zh-CN", Some(&snapshot))
                .connections
                .contains('—')
        );
        snapshot.core.lifecycle = CoreLifecycle::Stopped;
        snapshot.core.failure = None;
        let lang = Lang("zh-CN");
        assert_eq!(
            lifecycle_line("zh-CN", Some(&snapshot)),
            lang.tr("status_stopped")
        );
        assert_eq!(
            routing_intent::observed_line("zh-CN", Some(&snapshot)),
            lang.text("shell_readout_unknown")
        );
        assert_eq!(
            version_line("zh-CN", Some(&snapshot)),
            lang.text("core_source_live_unknown_version")
        );
        assert_eq!(
            observed_version("zh-CN", Some(&snapshot)),
            VersionFacts {
                engine: None,
                detail: lang.text("core_source_live_unknown_version").into_owned(),
            }
        );
    }

    #[test]
    fn without_a_snapshot_the_control_is_unavailable_not_startable() {
        let projection = project_control(None, false);
        assert_eq!(projection.action, None);
        assert_eq!(projection.label, CoreControlLabel::Unavailable);
    }
}
