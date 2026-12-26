//! The capture owner's answers for the remaining parity businesses.
//!
//! Every business in the catalogue drives the product's own control, and the
//! owner publishes the readback that control's result is drawn from. The
//! capture fixture therefore answers the typed intent with the owner's own
//! published state: the surface reads the new snapshot, and the pixels that
//! change are the owner's facts, never a surface-side guess.

use crate::capture::fixture::{rejected, rendered_scope};
use infiltrator_composition::capture_fixtures::demo;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::connection_view_preference::{ConnectionColumnSet, ConnectionViewIntent};
use infiltrator_contract::dns_leak::{DnsLeakOperation, DnsLeakReport, DnsLeakStatus};
use infiltrator_contract::doctor::DoctorStatus;
use infiltrator_contract::overview_layout::{
    OverviewCardKind, OverviewCardMoveDirection, OverviewLayoutSnapshot,
};
use infiltrator_contract::privileged_network::PrivilegedNetworkState;
use infiltrator_contract::provider_cache::RuleProviderCacheSnapshot;
use infiltrator_contract::reconnect_mask::ReconnectMaskSnapshot;
use infiltrator_contract::rule_trace_run::{
    RuleTraceExecution, RuleTraceOperation, RuleTraceOperationId, RuleTraceRequest,
};
use infiltrator_contract::rule_tracer::{
    RuleTracerSnapshot, TracerRuleOverride, TrafficContextSnapshot,
};
use infiltrator_contract::snapshot::CoreWatchdogState;
use infiltrator_contract::speedtest::{
    SpeedtestCancelOutcome, SpeedtestProgress, SpeedtestRunId, SpeedtestRunState,
    SpeedtestStartReceipt, SpeedtestTarget,
};
use infiltrator_contract::surface_snapshot::{DoctorCheckSnapshot, SurfaceSnapshot};
use infiltrator_contract::version::{
    CoreChannelSnapshot, CoreChannelStatus, CoreRelease, EngineNeutralReleaseChannel,
    EngineReleaseChannel,
};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::CoreScope;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::routing_intent::{
    RoutingIntent, RoutingIntentSnapshot, RoutingIntentStatus,
};
use lurker_core_ports::error::PortError;

/// The owner's answer to one typed intent, published on the snapshot the
/// surface will read back. Every branch publishes the owner's own state: no
/// branch invents a pixel fact the owner did not report.
///
/// The scenario name names the business the owner is answering for: two
/// businesses can share one typed intent and still have different owner
/// answers (a routing read the controller accepts and one it refuses).
pub(super) fn answer(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    scenario: Option<&str>,
    intent: CommandIntent,
) -> Result<CommandResult, PortError> {
    match intent {
        CommandIntent::ApplyConnectionViewPreference { intent } => {
            apply_connection_view(snapshot, scope, intent)
        }
        CommandIntent::MoveOverviewCard { kind, direction } => {
            move_overview_card(snapshot, scope, kind, direction)
        }
        CommandIntent::StartCore => start_core(snapshot, scope),
        CommandIntent::RestartCore => restart_core(snapshot, scope),
        CommandIntent::BootstrapDoctor => bootstrap_doctor(snapshot, scope),
        CommandIntent::RollbackCore => rollback_core(snapshot, scope),
        CommandIntent::CheckUpdates => check_updates(snapshot, scope),
        CommandIntent::RunPrivilegedNetworkRegression => run_privileged_network(snapshot, scope),
        CommandIntent::SetRoutingIntent { intent } => set_routing_intent(snapshot, scope, intent),
        CommandIntent::GetRoutingIntent => match scenario {
            // The authentication business is the controller's own refusal:
            // the owner publishes the authentication failure it observed.
            Some("shell-routing-intent-authentication") => {
                refuse_routing_intent_read(snapshot, scope)
            }
            _ => get_routing_intent(snapshot, scope),
        },
        CommandIntent::StartSpeedtest { target } => start_speedtest(snapshot, scope, &target),
        CommandIntent::CancelSpeedtestRun { run_id } => cancel_speedtest(snapshot, scope, run_id),
        CommandIntent::TestDnsLeak => test_dns_leak(snapshot, scope),
        CommandIntent::RefreshRuleProviders => match scenario {
            // The refresh-error business is the owner's own refusal: the
            // provider download failed, and the failure is retryable, so the
            // surface offers its retry over the same review.
            Some("rules-provider-refresh-error") => Err(PortError::Rejected(Failure::new(
                ErrorCode::Network,
                "the provider download timed out",
                true,
            ))),
            _ => refresh_rule_providers(snapshot, scope),
        },
        CommandIntent::SimulateRuleTrace { operation, request } => {
            simulate_rule_trace(snapshot, scope, operation, &request)
        }
        CommandIntent::ApplyTracerRuleOverride { request } => {
            apply_tracer_rule_override(snapshot, scope, request)
        }
        _ => Err(unsupported_intent()),
    }
}

/// The connection view preference: the owner publishes the mode and the
/// visible columns it now holds.
fn apply_connection_view(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    intent: ConnectionViewIntent,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "connection view preference")?;
    let page = snapshot
        .pages
        .settings
        .data
        .as_mut()
        .ok_or_else(|| rejected("NSH native capture fixture has no settings page"))?;
    let mut preference = page.connection_view.clone();
    match intent {
        ConnectionViewIntent::SetViewMode { mode } => preference.mode = mode,
        ConnectionViewIntent::ResetColumns => {
            preference.visible_columns = ConnectionColumnSet::all();
        }
        ConnectionViewIntent::ToggleColumn { column } => {
            let mut columns = preference.visible_columns.as_slice().to_vec();
            if columns.contains(&column) {
                columns.retain(|held| held != &column);
            } else {
                columns.push(column);
            }
            if columns.is_empty() {
                return Err(rejected(
                    "NSH native capture fixture cannot hide the last connection column",
                ));
            }
            preference.visible_columns = ConnectionColumnSet::new(columns).map_err(|error| {
                rejected(format!(
                    "NSH native capture fixture connection columns are invalid: {error}"
                ))
            })?;
        }
        ConnectionViewIntent::ResizeColumn { .. } => {
            return Err(rejected(
                "NSH native capture fixture does not resize connection columns",
            ));
        }
    }
    page.connection_view = preference;
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The card order: the owner publishes the order it now holds.
fn move_overview_card(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    kind: OverviewCardKind,
    direction: OverviewCardMoveDirection,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "overview card order")?;
    let mut order = snapshot.overview_layout.order.clone();
    let Some(index) = order.iter().position(|held| *held == kind) else {
        return Err(rejected(
            "NSH native capture fixture overview layout has no such card",
        ));
    };
    let target = match direction {
        OverviewCardMoveDirection::Up => index.checked_sub(1),
        OverviewCardMoveDirection::Down => Some(index + 1).filter(|next| *next < order.len()),
    };
    let Some(target) = target else {
        return Err(rejected(
            "NSH native capture fixture overview card cannot move past its neighbour",
        ));
    };
    order.swap(index, target);
    snapshot.overview_layout = OverviewLayoutSnapshot::new(order);
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The Core start/retry: the owner publishes the recovered lifecycle and the
/// mask that was covering the reconnect is gone.
fn start_core(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "core start")?;
    // Recovery publishes the owner's ready readback. The route-only fixture
    // is already Running, so this state word is also the visible proof that
    // the retry completed rather than merely replaying the healthy baseline.
    snapshot.core.lifecycle = CoreLifecycle::Ready;
    snapshot.core.failure = None;
    snapshot.core.watchdog.state = CoreWatchdogState::Recovered { attempts: 1 };
    snapshot.core.watchdog.consecutive_failures = 0;
    snapshot.reconnect_mask = ReconnectMaskSnapshot::normal();
    snapshot.versions.revision += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The Core restart: the owner publishes the generation the restart produced.
fn restart_core(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "core restart")?;
    snapshot.core.generation += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The doctor bootstrap: the owner publishes the recovered lifecycle and the
/// fresh diagnostics report the panel then reads. The fresh report is the
/// owner's own re-run: the Core came back, so the checks it could not run
/// before now pass, and the report says so.
fn bootstrap_doctor(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "doctor bootstrap")?;
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.failure = None;
    snapshot.core.watchdog.state = CoreWatchdogState::Recovered { attempts: 3 };
    snapshot.core.watchdog.consecutive_failures = 0;
    let mut report = demo::doctor_page();
    report.overall_healthy = true;
    report.last_run = "2026-12-20 12:05:00".to_owned();
    report.checks = report
        .checks
        .into_iter()
        .map(|check| DoctorCheckSnapshot {
            state: DoctorStatus::Pass,
            fix_available: false,
            detail: "the recovered Core passed this check".to_owned(),
            ..check
        })
        .collect();
    snapshot.pages.doctor = PageData::ready(report);
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The version rollback: the owner publishes the engine version it now runs
/// and the journal entry that names it, so the runtime row reads the
/// rollback it just performed.
fn rollback_core(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "core rollback")?;
    let target = snapshot
        .versions
        .rollback
        .target
        .clone()
        .ok_or_else(|| rejected("NSH native capture fixture has no rollback target"))?;
    snapshot.core.generation += 1;
    snapshot.core.core_version = Some(target.clone());
    // The overview page publishes the version the surface reads back, so the
    // rollback publishes it there too: one version, one home.
    if let Some(page) = snapshot.pages.overview.data.as_mut() {
        page.core_version = Some(target.clone());
    }
    snapshot.versions.rollback.current = Some(target);
    snapshot.versions.revision += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The update check: the owner publishes the channels it just observed, so
/// the runtime rows read the versions the check found.
fn check_updates(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "core version check")?;
    publish_release_channels(snapshot);
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// Publishes the release channels the owner observed for the running engine.
fn publish_release_channels(snapshot: &mut SurfaceSnapshot) {
    let Some(engine) = snapshot.core.identity.as_ref().map(|id| id.engine.clone()) else {
        return;
    };
    snapshot.versions.engine_id = engine.clone();
    snapshot.versions.channels = vec![CoreChannelSnapshot {
        engine_id: engine.clone(),
        channel: EngineReleaseChannel::common(engine.clone(), EngineNeutralReleaseChannel::Stable),
        status: CoreChannelStatus::Ready {
            release: CoreRelease {
                engine_id: engine,
                version: "v1.19.19".to_owned(),
                release_date: "2026-12-24".to_owned(),
            },
        },
    }];
    snapshot.versions.revision += 1;
}

/// The privileged-network regression: the owner publishes the transaction it
/// ran and the cleanup it confirmed.
fn run_privileged_network(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "privileged network regression")?;
    let operations = snapshot.privileged_network.operation_count + 1;
    snapshot.privileged_network.state = PrivilegedNetworkState::Cleaned;
    snapshot.privileged_network.operation_count = operations;
    snapshot.privileged_network.injected = true;
    snapshot.privileged_network.cleanup_attempted = true;
    snapshot.privileged_network.revision += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The routing intent write: the owner publishes the intent it now holds.
fn set_routing_intent(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    intent: RoutingIntent,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "routing intent")?;
    snapshot.core.routing_intent = RoutingIntentSnapshot {
        current: Some(intent.clone()),
        status: RoutingIntentStatus::Ready,
        failure: None,
    };
    if let Some(page) = snapshot.pages.overview.data.as_mut() {
        page.routing_intent = snapshot.core.routing_intent.clone();
    }
    snapshot.revision += 1;
    Ok(CommandResult::Produced {
        request_id: RequestId(snapshot.revision),
        output: Box::new(CommandOutput::RoutingIntentApplied { observed: intent }),
    })
}

/// The routing intent read: the owner publishes the intent it observed.
fn get_routing_intent(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "routing intent read")?;
    let observed = snapshot.core.routing_intent.clone();
    snapshot.revision += 1;
    Ok(CommandResult::Produced {
        request_id: RequestId(snapshot.revision),
        output: Box::new(CommandOutput::RoutingIntentObserved { snapshot: observed }),
    })
}

/// The routing intent read that the controller rejects: the owner publishes
/// the authentication failure it observed, so the surface offers its
/// controller-settings guide instead of a routing choice.
fn refuse_routing_intent_read(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "routing intent read")?;
    let failure = Failure::new(
        ErrorCode::Authentication,
        "the controller rejected the configured token",
        false,
    );
    snapshot.core.routing_intent = RoutingIntentSnapshot {
        current: snapshot.core.routing_intent.current.clone(),
        status: RoutingIntentStatus::Failed,
        failure: Some(failure.clone()),
    };
    snapshot.revision += 1;
    Err(PortError::Rejected(failure))
}

/// The speedtest start: the owner publishes the running run.
fn start_speedtest(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    target: &SpeedtestTarget,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "speedtest start")?;
    let run_id = SpeedtestRunId::new(snapshot.speedtest.revision + 1)
        .map_err(|error| rejected(format!("invalid speedtest run id: {error:?}")))?;
    snapshot.speedtest.state = SpeedtestRunState::Probing {
        run_id,
        target: target.clone(),
        progress: SpeedtestProgress {
            completed_targets: 0,
            total_targets: 1,
        },
    };
    snapshot.speedtest.revision += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Produced {
        request_id: RequestId(snapshot.revision),
        output: Box::new(CommandOutput::SpeedtestStarted(SpeedtestStartReceipt {
            run_id,
        })),
    })
}

/// The speedtest cancellation: the owner publishes the cancelled run.
fn cancel_speedtest(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    run_id: SpeedtestRunId,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "speedtest cancel")?;
    let SpeedtestRunState::Probing {
        target, progress, ..
    } = snapshot.speedtest.state.clone()
    else {
        return Err(rejected(
            "NSH native capture fixture has no running speedtest to cancel",
        ));
    };
    snapshot.speedtest.state = SpeedtestRunState::Cancelled {
        run_id,
        target,
        progress,
    };
    snapshot.speedtest.revision += 1;
    snapshot.revision += 1;
    Ok(CommandResult::Produced {
        request_id: RequestId(snapshot.revision),
        output: Box::new(CommandOutput::SpeedtestCancelled(
            SpeedtestCancelOutcome::Requested { run_id },
        )),
    })
}

/// The DNS leak probe: the owner publishes the cross-source report it
/// observed, so the leak verdict is the owner's fact.
fn test_dns_leak(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "DNS leak probe")?;
    let report = demo::dns_leak_report();
    snapshot.dns_leak = DnsLeakReport {
        operation: DnsLeakOperation::Completed,
        status: DnsLeakStatus::Ready,
        ..report
    };
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The provider refresh: the owner publishes the refreshed provider cache
/// and the providers it now holds.
fn refresh_rule_providers(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "rule provider refresh")?;
    let Some(page) = snapshot.pages.rules.data.as_mut() else {
        return Err(rejected("NSH native capture fixture has no rules page"));
    };
    page.provider_cache =
        RuleProviderCacheSnapshot::ready("/var/cache/musicfrog/rule-providers", 4, 96 * 1024);
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The rule trace: the owner publishes the execution it evaluated, so the
/// tracer panel reads the decision chain the owner published. The report is
/// the owner's readback of the request it just evaluated: the same query,
/// the same context, the rule of the published document that matched, and
/// the source that rule belongs to.
fn simulate_rule_trace(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    operation: RuleTraceOperationId,
    request: &RuleTraceRequest,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "rule trace")?;
    let Some(page) = snapshot.pages.rules.data.as_ref() else {
        return Err(rejected("NSH native capture fixture has no rules page"));
    };
    let Some(document) = page.document.as_ref() else {
        return Err(rejected("NSH native capture fixture has no rule document"));
    };
    let Some(matched) = document.rules.first() else {
        return Err(rejected(
            "NSH native capture fixture rule document is empty",
        ));
    };
    let mut report = RuleTracerSnapshot::demo_fixture();
    report.source = Some(document.source.clone());
    report.active_query = request.query.trim().to_owned();
    // The model's own request context is the domain the query names; the
    // report the owner publishes answers for exactly that context, so the
    // shared model can bind the published chain to the draft it sent.
    report.simulated_context = TrafficContextSnapshot {
        domain: Some(report.active_query.clone()),
        ..TrafficContextSnapshot::default()
    };
    if let Some(chain) = report.decision_chain.as_mut() {
        chain.hit_rule_index = Some(0);
        chain.matched_rule_raw = matched.rule.clone();
        chain.target_proxy = matched
            .rule
            .rsplit(',')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
    }
    snapshot.rule_trace = RuleTraceExecution {
        revision: snapshot.rule_trace.revision + 1,
        operation_id: Some(operation),
        report_id: Some(operation),
        operation: RuleTraceOperation::Completed,
        report: Some(report.clone()),
        ..snapshot.rule_trace.clone()
    };
    if let Some(page) = snapshot.pages.rules.data.as_mut() {
        page.tracer = report;
    }
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The traced override: the owner publishes the rule list it rewrote.
fn apply_tracer_rule_override(
    snapshot: &mut SurfaceSnapshot,
    scope: Option<CoreScope>,
    request: TracerRuleOverride,
) -> Result<CommandResult, PortError> {
    let _ = rendered_scope(snapshot, scope.as_ref(), "traced rule override")?;
    let Some(page) = snapshot.pages.rules.data.as_mut() else {
        return Err(rejected("NSH native capture fixture has no rules page"));
    };
    let Some(document) = page.document.as_mut() else {
        return Err(rejected("NSH native capture fixture has no rule document"));
    };
    let Some(definition) = document.rules.get_mut(request.rule_index) else {
        return Err(rejected(
            "NSH native capture fixture traced rule index is out of range",
        ));
    };
    definition.rule = request.expected_rule.clone();
    if let Some(rule) = page.rules.get_mut(request.rule_index) {
        rule.raw = request.expected_rule.clone();
        rule.proxy = request.new_target.clone();
    }
    snapshot.revision += 1;
    Ok(CommandResult::Completed {
        request_id: RequestId(snapshot.revision),
    })
}

/// The failure the capture owner publishes when it has no answer for a
/// typed intent: an explicit refusal, never a silent no-op.
pub(super) fn unsupported_intent() -> PortError {
    PortError::Rejected(Failure::unsupported(
        "NSH native capture fixture answers only the owner readbacks its own capture businesses exercise",
    ))
}
