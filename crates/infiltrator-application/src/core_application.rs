use self::execution::closed_failure;
use crate::closed_connections_application::ClosedConnectionsApplication;
use crate::command_application::handler::CommandHandler;
use crate::command_capability::validate_terminal_scope;
use crate::core_capability_application::CoreCapabilityApplication;
use crate::geo_observation_application::GeoObservationApplication;
use crate::log_application::LogApplication;
use crate::log_stream::LogPump;
use crate::outbound_application::preferences::OutboundUiPreferencesApplication;
use crate::public_ip_probe_application::PublicIpProbeApplication;
use crate::rule_provider_runtime_application::RuleProviderRuntimeApplication;
use crate::settings_application::SettingsApplication;
use crate::speedtest_application::{
    SpeedtestApplication, SpeedtestCompletionAdmission, SpeedtestTaskOutcome,
};
use crate::traffic_audit_application::TrafficAuditApplication;
use crate::traffic_history_application::TrafficHistoryApplication;
use crate::traffic_waveform_application::TrafficWaveformApplication;
use futures_util::lock;
use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::core_identity::{CoreCommandOutcome, CoreCommandRequest};
use infiltrator_contract::snapshot::{CoreEvent, CoreSnapshot};
use infiltrator_contract::speedtest::{SpeedtestRunId, SpeedtestSnapshot};
use infiltrator_domain::core_state;
use infiltrator_domain::core_state::{CoreState, CoreStateMachine};
use infiltrator_ports::active_profile_reference_store::ActiveProfileOwnerLease;
use infiltrator_ports::application_runtime::ApplicationRuntime;
use infiltrator_ports::geo_database::GeoDatabasePort;
use infiltrator_ports::overview::OverviewReader;
use infiltrator_ports::rule_provider_runtime::RuleProviderPort;
use infiltrator_ports::runtime_stream::RuntimeStreamPort;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceWriteAuthorization;
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreGeneration, CoreIdentity, CoreScope};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::core_process::CoreProcessStartAdmission;
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::core_scope::{CoreScopeObservation, CoreScopeSource};
use lurker_core_ports::error::PortError;
use lurker_core_ports::outbound::OutboundPort;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time;

#[path = "core_watchdog.rs"]
mod watchdog_runtime;

#[path = "core_application/capability.rs"]
mod capability;
mod command_name;
mod dispatch;
mod execution;
mod runtime_projection;

const EVENT_CAPACITY: usize = 256;
const DISPATCH_CAPACITY: usize = 256;
const DEFAULT_READINESS_TIMEOUT: time::Duration = time::Duration::from_secs(15);
const DEFAULT_READINESS_POLL_INTERVAL: time::Duration = time::Duration::from_millis(250);
static NEXT_SESSION_NAMESPACE: AtomicU64 = AtomicU64::new(1);

fn install_owner_port<T: ?Sized>(
    closed: &AtomicBool,
    slot: &RwLock<Option<Arc<T>>>,
    port: Arc<T>,
    label: &str,
) -> Result<(), Failure> {
    let mut slot = slot.write().expect("owner port lock");
    if closed.load(Ordering::Acquire) {
        return Err(closed_failure());
    }
    if slot.is_some() {
        return Err(Failure::new(
            ErrorCode::InvalidState,
            format!("{label} is already installed for this Core owner"),
            false,
        ));
    }
    *slot = Some(port);
    Ok(())
}

/// Readiness retry policy expressed entirely in standard-library values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadinessPolicy {
    pub timeout: time::Duration,
    pub poll_interval: time::Duration,
}

impl Default for ReadinessPolicy {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_READINESS_TIMEOUT,
            poll_interval: DEFAULT_READINESS_POLL_INTERVAL,
        }
    }
}

struct StateMirror {
    state: CoreState,
    revision: u64,
}

enum ActiveProfileOwnerBindingState {
    Unbound,
    Bound(Arc<dyn ActiveProfileOwnerLease>),
    Releasing,
    Released,
}

struct Inner {
    logs: LogApplication,
    log_pump: Mutex<Option<LogPump>>,
    telemetry: lock::Mutex<telemetry::TelemetryState>,
    process: Arc<dyn CoreProcess>,
    readiness: Arc<dyn CoreReadiness>,
    overview: Option<Arc<dyn OverviewReader>>,
    readiness_policy: ReadinessPolicy,
    runtime: Arc<dyn ApplicationRuntime>,
    command_handler: RwLock<Option<Arc<dyn CommandHandler>>>,
    outbound_port: RwLock<Option<Arc<dyn OutboundPort>>>,
    rule_provider_port: RwLock<Option<Arc<dyn RuleProviderPort>>>,
    geo_database_port: RwLock<Option<Arc<dyn GeoDatabasePort>>>,
    outbound_ui_preferences: OutboundUiPreferencesApplication,
    public_ip_probe: RwLock<Option<PublicIpProbeApplication>>,
    /// The one geo observation owner. The surface reader projects its
    /// scope-bound readback into `SurfaceSnapshot.geo_observation`.
    geo_observation: RwLock<Option<GeoObservationApplication>>,
    /// The one live traffic sample history. Both the surface reader (which
    /// records samples) and the command handler (which clears them on an
    /// explicit owner command) derive their owner from this single instance;
    /// `Clone` shares the same `Arc<Mutex<_>>`, so a reset is never fake.
    traffic_waveform: TrafficWaveformApplication,
    /// The one rolling seven-day traffic history. The surface reader records
    /// samples into it and the command handler clears the same instance.
    traffic_history: RwLock<Option<TrafficHistoryApplication>>,
    /// The one closed-connection history shared by scoped observations,
    /// command clear, and the surface reader's authoritative readback.
    closed_connections: ClosedConnectionsApplication,
    speedtest: RwLock<Option<SpeedtestApplication>>,
    core_capabilities: RwLock<CoreCapabilityApplication>,
    dispatch_tx: SyncSender<DispatchedMessage>,
    commands: lock::Mutex<()>,
    operation: lock::Mutex<()>,
    closed: AtomicBool,
    active_command: AtomicBool,
    state: RwLock<StateMirror>,
    watchdog: Mutex<watchdog_runtime::WatchdogRuntime>,
    next_request_id: AtomicU64,
    session_namespace: u64,
    core_identity: RwLock<Option<CoreIdentity>>,
    active_profile_owner_binding: Mutex<ActiveProfileOwnerBindingState>,
    next_session_sequence: AtomicU64,
    events: Mutex<VecDeque<CoreEvent>>,
}

#[path = "core_application/geo_observation.rs"]
mod geo_observation;
#[path = "core_application/public_ip_probe.rs"]
mod public_ip_probe;
#[path = "core_application/traffic_history.rs"]
mod traffic_history;

pub(super) struct DispatchedCommand {
    request_id: RequestId,
    request: CoreCommandRequest,
    reply: Sender<CoreCommandOutcome>,
}

pub(super) enum DispatchedMessage {
    Command(DispatchedCommand),
    SpeedtestCompleted {
        scope: CoreScope,
        run_id: SpeedtestRunId,
        outcome: SpeedtestTaskOutcome,
    },
}

/// The single application owner of Core lifecycle operations.
///
/// `CoreApplication` serializes side-effecting commands, drives the pure
/// domain reducer, and publishes bounded contract events. It is intentionally
/// constructed with ports rather than `MihomoClient`, `ConfigManager`, or an
/// operating-system implementation.
#[derive(Clone)]
pub struct CoreApplication {
    inner: Arc<Inner>,
}

impl CoreScopeSource for CoreApplication {
    fn scope_observation(&self) -> CoreScopeObservation {
        let snapshot = self.snapshot();
        match &snapshot.lifecycle {
            CoreLifecycle::Ready | CoreLifecycle::Running => match snapshot.scope() {
                Some(scope) => CoreScopeObservation::Observed(scope),
                None => CoreScopeObservation::Unavailable,
            },
            CoreLifecycle::Stopped
            | CoreLifecycle::Starting
            | CoreLifecycle::Stopping
            | CoreLifecycle::Failed => CoreScopeObservation::Unavailable,
        }
    }
}

impl CoreApplication {
    /// Return the exact persisted active-profile owner binding installed when
    /// this application was composed. The bound generation is stable across
    /// later process restarts and must not be reconstructed from a snapshot.
    pub fn active_profile_reference_write_authorization(
        &self,
    ) -> Result<ActiveProfileReferenceWriteAuthorization, Failure> {
        let state = self
            .inner
            .active_profile_owner_binding
            .lock()
            .map_err(|_| {
                Failure::new(
                    ErrorCode::Internal,
                    "active Core owner binding lock is poisoned",
                    false,
                )
            })?;
        match &*state {
            ActiveProfileOwnerBindingState::Bound(binding) => {
                Ok(ActiveProfileReferenceWriteAuthorization::BoundOwner {
                    identity: binding.identity().clone(),
                    generation: binding.generation(),
                })
            }
            ActiveProfileOwnerBindingState::Unbound => Err(Failure::new(
                ErrorCode::NotReady,
                "Core has no active-profile owner binding",
                true,
            )),
            ActiveProfileOwnerBindingState::Releasing => Err(Failure::new(
                ErrorCode::NotReady,
                "Core active-profile owner binding is being released",
                true,
            )),
            ActiveProfileOwnerBindingState::Released => Err(Failure::new(
                ErrorCode::InvalidState,
                "Core active-profile owner binding has been released",
                false,
            )),
        }
    }

    /// Tie the selected engine reference to this single Core owner. The guard
    /// is released only after `close` successfully reaches terminal state.
    pub fn install_active_profile_owner_binding(
        &self,
        binding: Box<dyn ActiveProfileOwnerLease>,
    ) -> Result<(), Failure> {
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(closed_failure());
        }
        let mut state = self
            .inner
            .active_profile_owner_binding
            .lock()
            .expect("active profile owner binding lock");
        match &*state {
            ActiveProfileOwnerBindingState::Unbound => {
                *state = ActiveProfileOwnerBindingState::Bound(Arc::from(binding));
                Ok(())
            }
            ActiveProfileOwnerBindingState::Bound(_) => Err(Failure::new(
                ErrorCode::InvalidState,
                "Core owner already has an active profile reference binding",
                false,
            )),
            ActiveProfileOwnerBindingState::Released => Err(Failure::new(
                ErrorCode::InvalidState,
                "a closed Core owner cannot acquire a profile reference binding",
                false,
            )),
            ActiveProfileOwnerBindingState::Releasing => Err(Failure::new(
                ErrorCode::NotReady,
                "Core owner profile binding release is still in progress",
                true,
            )),
        }
    }

    pub fn new(
        process: Arc<dyn CoreProcess>,
        readiness: Arc<dyn CoreReadiness>,
        runtime: Arc<dyn ApplicationRuntime>,
    ) -> Self {
        Self::build(
            process,
            readiness,
            None,
            ReadinessPolicy::default(),
            runtime,
        )
    }

    /// Construct a lifecycle-only application with an explicit readiness
    /// policy. Tests and embedders can choose a smaller budget without
    /// changing the production default.
    pub fn new_with_policy(
        process: Arc<dyn CoreProcess>,
        readiness: Arc<dyn CoreReadiness>,
        readiness_policy: ReadinessPolicy,
        runtime: Arc<dyn ApplicationRuntime>,
    ) -> Self {
        Self::build(process, readiness, None, readiness_policy, runtime)
    }

    /// Construct the application with the optional Overview reader wired in
    /// for telemetry sampling.
    pub fn new_with_overview(
        process: Arc<dyn CoreProcess>,
        readiness: Arc<dyn CoreReadiness>,
        overview: Arc<dyn OverviewReader>,
        runtime: Arc<dyn ApplicationRuntime>,
    ) -> Self {
        Self::build(
            process,
            readiness,
            Some(overview),
            ReadinessPolicy::default(),
            runtime,
        )
    }

    /// Construct an application with both an Overview port and an explicit
    /// readiness policy.
    pub fn new_with_overview_and_policy(
        process: Arc<dyn CoreProcess>,
        readiness: Arc<dyn CoreReadiness>,
        overview: Arc<dyn OverviewReader>,
        readiness_policy: ReadinessPolicy,
        runtime: Arc<dyn ApplicationRuntime>,
    ) -> Self {
        Self::build(
            process,
            readiness,
            Some(overview),
            readiness_policy,
            runtime,
        )
    }

    fn build(
        process: Arc<dyn CoreProcess>,
        readiness: Arc<dyn CoreReadiness>,
        overview: Option<Arc<dyn OverviewReader>>,
        readiness_policy: ReadinessPolicy,
        runtime: Arc<dyn ApplicationRuntime>,
    ) -> Self {
        let (dispatch_tx, dispatch_rx) = sync_channel(DISPATCH_CAPACITY);
        let core_identity = process.core_identity();
        let session_namespace = NEXT_SESSION_NAMESPACE
            .fetch_add(1, Ordering::Relaxed)
            .max(1);
        let inner = Arc::new(Inner {
            logs: LogApplication::default(),
            log_pump: Mutex::new(None),
            telemetry: lock::Mutex::new(telemetry::TelemetryState::default()),
            process,
            readiness,
            overview,
            readiness_policy,
            runtime: Arc::clone(&runtime),
            command_handler: RwLock::new(None),
            outbound_port: RwLock::new(None),
            rule_provider_port: RwLock::new(None),
            geo_database_port: RwLock::new(None),
            outbound_ui_preferences: OutboundUiPreferencesApplication::default(),
            public_ip_probe: RwLock::new(None),
            geo_observation: RwLock::new(None),
            traffic_waveform: TrafficWaveformApplication::new(),
            traffic_history: RwLock::new(None),
            closed_connections: ClosedConnectionsApplication::default(),
            speedtest: RwLock::new(None),
            core_capabilities: RwLock::new(CoreCapabilityApplication::without_provider()),
            dispatch_tx,
            commands: lock::Mutex::new(()),
            operation: lock::Mutex::new(()),
            closed: AtomicBool::new(false),
            active_command: AtomicBool::new(false),
            state: RwLock::new(StateMirror {
                state: CoreState::Idle { generation: 0 },
                revision: 0,
            }),
            watchdog: Mutex::new(watchdog_runtime::WatchdogRuntime::default()),
            next_request_id: AtomicU64::new(1),
            session_namespace,
            core_identity: RwLock::new(core_identity),
            active_profile_owner_binding: Mutex::new(ActiveProfileOwnerBindingState::Unbound),
            next_session_sequence: AtomicU64::new(1),
            events: Mutex::new(VecDeque::with_capacity(EVENT_CAPACITY)),
        });
        runtime_projection::spawn_dispatch_worker(Arc::downgrade(&inner), dispatch_rx, runtime);
        Self { inner }
    }

    /// Install the non-lifecycle command facade used by a full product
    /// composition. Lifecycle and routing-intent commands remain owned by this
    /// application; every other intent is delegated to the handler or
    /// rejected with a typed Unsupported failure.
    pub fn install_command_handler(&self, handler: Arc<dyn CommandHandler>) {
        let mut slot = self
            .inner
            .command_handler
            .write()
            .expect("command handler lock");
        assert!(
            !self.inner.closed.load(Ordering::Acquire),
            "cannot configure a closed application"
        );
        *slot = Some(handler);
    }

    /// Install the single public IP probe owner for this Core application.
    pub fn install_public_ip_probe_application(
        &self,
        owner: PublicIpProbeApplication,
    ) -> Result<(), Failure> {
        public_ip_probe::install_public_ip_probe_application(self, owner)
    }

    pub fn public_ip_probe_application(&self) -> Option<PublicIpProbeApplication> {
        public_ip_probe::public_ip_probe_application(self)
    }

    /// Install the single geo observation owner for this Core application.
    pub fn install_geo_observation_application(
        &self,
        owner: GeoObservationApplication,
    ) -> Result<(), Failure> {
        geo_observation::install_geo_observation_application(self, owner)
    }

    pub fn geo_observation_application(&self) -> Option<GeoObservationApplication> {
        geo_observation::geo_observation_application(self)
    }

    /// Install the single rolling traffic-history owner for this Core application.
    pub fn install_traffic_history_application(
        &self,
        owner: TrafficHistoryApplication,
    ) -> Result<(), Failure> {
        traffic_history::install_traffic_history_application(self, owner)
    }

    pub fn traffic_history_application(&self) -> Option<TrafficHistoryApplication> {
        traffic_history::traffic_history_application(self)
    }

    /// Register the owner-scoped outbound port shared by command dispatch and
    /// surface observation. The port is installed once so its adapter-local
    /// inventory revision cannot fork between consumers.
    pub fn install_outbound_port(&self, port: Arc<dyn OutboundPort>) -> Result<(), Failure> {
        let mut slot = self
            .inner
            .outbound_port
            .write()
            .expect("outbound port lock");
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(closed_failure());
        }
        if slot.is_some() {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "outbound port is already installed for this core owner",
                false,
            ));
        }
        *slot = Some(port);
        Ok(())
    }

    /// Install the single speedtest state owner associated with this Core actor.
    pub fn install_speedtest_application(
        &self,
        application: SpeedtestApplication,
    ) -> Result<(), Failure> {
        let mut slot = self
            .inner
            .speedtest
            .write()
            .expect("speedtest application lock");
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(closed_failure());
        }
        if slot.is_some() {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "speedtest application is already installed for this Core owner",
                false,
            ));
        }
        *slot = Some(application);
        Ok(())
    }

    /// Read the canonical speedtest projection from the Core-owned run state.
    pub fn speedtest_snapshot(&self) -> SpeedtestSnapshot {
        self.inner
            .speedtest
            .read()
            .expect("speedtest application lock")
            .as_ref()
            .map(SpeedtestApplication::snapshot)
            .unwrap_or_else(|| {
                SpeedtestSnapshot::unavailable(Failure::unsupported(
                    "speedtest is not configured for this Core owner",
                ))
            })
    }

    pub(crate) fn speedtest_application(&self) -> Result<SpeedtestApplication, Failure> {
        self.inner
            .speedtest
            .read()
            .expect("speedtest application lock")
            .clone()
            .ok_or_else(|| Failure::unsupported("speedtest is not configured for this Core owner"))
    }

    pub(super) fn finish_speedtest_task(
        &self,
        scope: CoreScope,
        run_id: SpeedtestRunId,
        outcome: SpeedtestTaskOutcome,
    ) -> SpeedtestCompletionAdmission {
        let Ok(speedtest) = self.speedtest_application() else {
            return SpeedtestCompletionAdmission::IgnoredStaleRun {
                completed: run_id,
                current: None,
            };
        };
        let current_scope = self.snapshot().scope();
        speedtest.finish(run_id, &scope, current_scope.as_ref(), outcome)
    }

    /// Clone the installed owner port for composition into commands and
    /// read-only surface projections.
    pub fn outbound_port(&self) -> Option<Arc<dyn OutboundPort>> {
        self.inner
            .outbound_port
            .read()
            .expect("outbound port lock")
            .clone()
    }

    /// Register the single rule-provider adapter shared by application
    /// commands and surface reads, so both use one revision fence.
    pub fn install_rule_provider_port(
        &self,
        port: Arc<dyn RuleProviderPort>,
    ) -> Result<(), Failure> {
        install_owner_port(
            &self.inner.closed,
            &self.inner.rule_provider_port,
            port,
            "rule-provider port",
        )
    }

    pub fn rule_provider_port(&self) -> Option<Arc<dyn RuleProviderPort>> {
        self.inner
            .rule_provider_port
            .read()
            .expect("rule-provider port lock")
            .clone()
    }

    /// Build the owner-scoped rule-provider use-case over the same adapter
    /// instance installed for command dispatch and surface reads.
    pub fn rule_provider_runtime_application(&self) -> Option<RuleProviderRuntimeApplication> {
        Some(RuleProviderRuntimeApplication::new(
            self.rule_provider_port()?,
            self.core_capability_application(),
        ))
    }

    /// Register the single Geo trigger adapter for this Core owner.
    pub fn install_geo_database_port(&self, port: Arc<dyn GeoDatabasePort>) -> Result<(), Failure> {
        install_owner_port(
            &self.inner.closed,
            &self.inner.geo_database_port,
            port,
            "Geo database port",
        )
    }

    pub fn geo_database_port(&self) -> Option<Arc<dyn GeoDatabasePort>> {
        self.inner
            .geo_database_port
            .read()
            .expect("Geo database port lock")
            .clone()
    }

    /// Clone the owner-scoped outbound preference state shared by typed
    /// commands and surface readback.
    pub fn outbound_ui_preferences_application(&self) -> OutboundUiPreferencesApplication {
        self.inner.outbound_ui_preferences.clone()
    }

    /// The shared live traffic history owner. The command handler and the
    /// surface reader must both be composed from this one instance.
    pub fn traffic_waveform_application(&self) -> TrafficWaveformApplication {
        self.inner.traffic_waveform.clone()
    }

    /// The traffic-audit owner installed with the command handler.
    ///
    /// A Core owner without that facade refuses instead of letting a surface
    /// create a private second audit.
    pub fn traffic_audit_application(&self) -> Result<TrafficAuditApplication, Failure> {
        let handler = self.inner.command_handler.read().map_err(|_| {
            Failure::new(
                ErrorCode::Internal,
                "Core command handler lock is poisoned",
                false,
            )
        })?;
        handler
            .as_ref()
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::NotReady,
                    "Core has no installed command handler",
                    true,
                )
            })?
            .traffic_audit_application()
    }

    /// The one closed-connection history owner. The surface reader records
    /// into it and publishes its readback; `ClearClosedConnections` resets
    /// this same instance, so no host or surface keeps a second list.
    pub fn closed_connections_application(&self) -> ClosedConnectionsApplication {
        self.inner.closed_connections.clone()
    }

    pub fn log_application(&self) -> LogApplication {
        self.inner.logs.clone()
    }

    /// Borrow the one persisted-settings owner from the installed command
    /// handler. A Core owner without that facade keeps the typed unsupported
    /// answer instead of making a surface open its own settings store.
    pub fn settings_application(&self) -> Result<SettingsApplication, Failure> {
        let handler = self.inner.command_handler.read().map_err(|_| {
            Failure::new(
                ErrorCode::Internal,
                "Core command handler lock is poisoned",
                false,
            )
        })?;
        handler
            .as_ref()
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::NotReady,
                    "Core has no installed command handler",
                    true,
                )
            })?
            .settings_application()
    }

    pub fn install_log_stream_port(
        &self,
        stream_port: Arc<dyn RuntimeStreamPort>,
    ) -> Result<(), Failure> {
        let mut slot = self.inner.log_pump.lock().expect("log driver");
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(closed_failure());
        }
        slot.take();
        let weak = Arc::downgrade(&self.inner);
        let scope_source: Arc<dyn CoreScopeSource> = Arc::new(self.clone());
        let pump = LogPump::spawn(
            self.inner.logs.clone(),
            scope_source,
            stream_port,
            self.inner.runtime.clone(),
            move || {
                weak.upgrade()
                    .map(|inner| CoreApplication { inner }.snapshot().lifecycle_snapshot())
            },
        )?;
        *slot = Some(pump);
        Ok(())
    }
    /// Return the latest immutable contract projection.
    pub fn snapshot(&self) -> CoreSnapshot {
        let mirror = self.inner.state.read().expect("core state lock");
        runtime_projection::snapshot_from_state(
            &mirror.state,
            mirror.revision,
            self.watchdog_snapshot(),
            self.current_core_identity(),
            runtime_projection::current_epoch_ms(),
        )
    }

    /// Current lifecycle generation used to fence delayed surface work.
    pub fn generation(&self) -> u64 {
        self.snapshot().generation
    }

    /// Identity of the active core session. Unlike generation, this also
    /// separates sessions created by different application instances.
    pub fn session_token(&self) -> Option<SessionToken> {
        self.snapshot().session_token
    }

    /// Reject delayed work that belongs to a previous core session.
    pub fn check_session(&self, session_token: SessionToken) -> Result<(), Failure> {
        if self.session_token() == Some(session_token) {
            Ok(())
        } else {
            Err(Failure::new(
                ErrorCode::InvalidState,
                "stale core session token",
                false,
            ))
        }
    }

    /// Drain a bounded batch of application events for a frame-driven or FFI
    /// surface. The queue drops the oldest event when it reaches capacity.
    pub fn drain_events(&self) -> Vec<CoreEvent> {
        let mut events = self.inner.events.lock().expect("core event queue lock");
        events.drain(..).collect()
    }

    /// Adopt a host process that was started by another host lifecycle
    /// callback. This is the composition-root seam for Android `VpnService`
    /// and desktop boot attach flows; it never calls `start` on the process.
    /// An adopted process that fails readiness is stopped before failure is
    /// published, so an unverified child cannot remain silently active.
    pub async fn adopt_if_running(&self) -> Result<bool, Failure> {
        let _operation = self.inner.operation.lock().await;
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(closed_failure());
        }
        if !matches!(self.current_state(), CoreState::Idle { .. }) {
            return Ok(false);
        }

        let status = self.inner.process.status().await.map_err(Failure::from)?;
        if !matches!(status, CoreLifecycle::Running | CoreLifecycle::Ready) {
            return Ok(false);
        }

        self.clear_active_core_version();
        let (session_token, started_at_epoch_ms) = self.allocate_session();
        self.apply_domain_event(core_state::CoreEvent::StartRequested {
            session_token,
            started_at_epoch_ms,
        });
        match self
            .wait_for_readiness(session_token, self.inner.readiness_policy.timeout)
            .await
        {
            Ok(endpoint) => {
                self.refresh_active_core_version().await;
                self.apply_domain_event(core_state::CoreEvent::ReadinessSuccess {
                    session_token,
                    endpoint,
                });
                Ok(true)
            }
            Err(error) => {
                let failure = self.stop_after_readiness_failure(error).await;
                self.apply_domain_event(core_state::CoreEvent::StartFailed {
                    session_token,
                    error: failure.message.clone(),
                });
                Err(failure)
            }
        }
    }

    fn allocate_request_id(&self) -> RequestId {
        RequestId::new(self.inner.next_request_id.fetch_add(1, Ordering::Relaxed))
    }

    fn allocate_session_token(&self) -> SessionToken {
        let sequence = self
            .inner
            .next_session_sequence
            .fetch_add(1, Ordering::Relaxed)
            .max(1);
        SessionToken::new((u128::from(self.inner.session_namespace) << 64) | u128::from(sequence))
    }

    /// Start a new Core session.
    ///
    /// The owner stamps the session start here, once, and the domain state
    /// carries it with the session token through every later transition.
    /// Nothing downstream has to infer a session start from a lifecycle
    /// stage or from a clock of its own.
    fn allocate_session(&self) -> (SessionToken, u64) {
        (
            self.allocate_session_token(),
            runtime_projection::current_epoch_ms(),
        )
    }

    fn current_state(&self) -> CoreState {
        self.inner
            .state
            .read()
            .expect("core state lock")
            .state
            .clone()
    }

    fn apply_domain_event(&self, event: core_state::CoreEvent) {
        let snapshot = {
            let mut mirror = self.inner.state.write().expect("core state lock");
            let (state, warning) = CoreStateMachine::step(&mirror.state, event);
            mirror.state = state;
            mirror.revision = mirror.revision.saturating_add(1);
            if let Some(warning) = warning {
                log::warn!(target: "infiltrator-application", "core domain transition warning: {warning}");
            }
            runtime_projection::snapshot_from_state(
                &mirror.state,
                mirror.revision,
                self.watchdog_snapshot(),
                self.current_core_identity(),
                runtime_projection::current_epoch_ms(),
            )
        };
        self.inner.logs.observe_core(&snapshot);
        if let Some(speedtest) = self
            .inner
            .speedtest
            .read()
            .expect("speedtest application lock")
            .as_ref()
        {
            let scope = snapshot.scope();
            speedtest.invalidate_scope(scope.as_ref());
        }
        self.push_event(CoreEvent::SnapshotUpdated(snapshot));
    }

    fn push_event(&self, event: CoreEvent) {
        let mut events = self.inner.events.lock().expect("core event queue lock");
        if events.len() == EVENT_CAPACITY {
            events.pop_front();
        }
        events.push_back(event);
    }

    /// Produce a typed fail-closed result when a surface has no observed Core
    /// scope. This does not inspect the current owner scope and performs no
    /// command work.
    pub fn reject_missing_scope(&self, intent: CommandIntent) -> CoreCommandOutcome {
        let request_id = self.allocate_request_id();
        let failure = Failure::new(
            ErrorCode::InvalidState,
            "requesting surface has not observed an active core scope",
            false,
        );
        self.push_event(CoreEvent::CommandFailed {
            scope: None,
            request_id,
            kind: intent.kind(),
            failure: failure.clone(),
        });
        CoreCommandOutcome {
            scope: None,
            result: CommandResult::Rejected {
                request_id,
                failure,
            },
        }
    }
}

/// Inbound command client bound to one immutable scope observed by a UI
/// surface. A new client is created when that surface accepts a newer scope.
#[derive(Clone)]
pub struct ScopedCoreCommandClient {
    application: CoreApplication,
    observed_scope: CoreScope,
}

impl ScopedCoreCommandClient {
    pub fn new(application: CoreApplication, observed_scope: CoreScope) -> Self {
        Self {
            application,
            observed_scope,
        }
    }

    pub fn observed_scope(&self) -> &CoreScope {
        &self.observed_scope
    }

    pub async fn execute(&self, intent: CommandIntent) -> CoreCommandOutcome {
        let outcome = self
            .application
            .execute_scoped(CoreCommandRequest {
                scope: self.observed_scope.clone(),
                intent: intent.clone(),
            })
            .await;
        validate_terminal_scope(&self.observed_scope, &intent, outcome)
    }

    pub fn dispatch_tracked(
        &self,
        intent: CommandIntent,
    ) -> (RequestId, Receiver<CoreCommandOutcome>) {
        self.application
            .dispatch_scoped_tracked(CoreCommandRequest {
                scope: self.observed_scope.clone(),
                intent,
            })
    }

    /// Read only while the owner's current scope still equals the scope this
    /// surface observed. Lifecycle transitions that advance generation must
    /// bind a new client from their terminal outcome or accepted snapshot.
    pub fn snapshot(&self) -> Result<CoreSnapshot, Failure> {
        let snapshot = self.application.snapshot();
        if snapshot.scope().as_ref() != Some(&self.observed_scope) {
            return Err(Failure::new(
                ErrorCode::InvalidState,
                "observed core scope is stale; refresh the surface snapshot",
                false,
            ));
        }
        Ok(snapshot)
    }
}

#[path = "core_application/editor.rs"]
mod editor;

#[path = "core_application/lifecycle_port.rs"]
mod lifecycle_port;

#[cfg(test)]
#[path = "core_application/test_support.rs"]
pub(crate) mod test_support;

#[path = "core_telemetry.rs"]
mod telemetry;
#[cfg(test)]
#[path = "core_application_tests.rs"]
pub(crate) mod tests;
