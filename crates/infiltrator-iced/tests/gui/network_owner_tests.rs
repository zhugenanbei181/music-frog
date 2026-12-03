//! test-intent: behavior
use crate::test_mounts::command_harness::RecordingHandler;
use crate::test_mounts::command_harness::recording_application;
use futures_util::StreamExt;
use iced::Task;
use iced_runtime::Action;
use iced_runtime::task::into_stream;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::command_application::handler::{
    CommandFuture, CommandHandler, CommandOutputFuture, ValidatedCoreCommandScope,
};
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::core_capability_application::CoreCapabilityApplication;
use infiltrator_application::ip_quality_application::IpQualityApplication;
use infiltrator_application::public_ip_probe_application::PublicIpProbeApplication;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::core_capabilities::{
    AdapterCapabilityDecision, AdapterRevision, CORE_OPERATIONS, CoreCapabilityEntry,
    CoreCapabilityMatrix, CoreCapabilityScope, EngineCapabilityDecision, HostCapabilityDecision,
};
use infiltrator_contract::ip_quality::{IpQualitySnapshot, IpQualityStatus};
use infiltrator_contract::public_ip::{PublicIpProbeSnapshot, PublicIpProbeStatus};
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_iced::state::AppState;
use infiltrator_iced::types::message::bus::Message;
use infiltrator_ports::capability_provider::CapabilityProvider;
use infiltrator_ports::core_capability_provider::{
    CoreCapabilityProvider, CoreCapabilityProviderError,
};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::identity::{CoreVersion, EngineId};
use std::sync::Arc;
use tokio::runtime::Builder;

struct RecordingOwnerHandler {
    recorder: Arc<RecordingHandler>,
    owner: CommandApplication,
}

impl CommandHandler for RecordingOwnerHandler {
    fn handle(&self, intent: CommandIntent) -> CommandFuture {
        drop(self.recorder.handle(intent.clone()));
        self.owner.handle(intent)
    }

    fn handle_scoped(
        &self,
        scope: ValidatedCoreCommandScope,
        intent: CommandIntent,
    ) -> CommandFuture {
        drop(self.recorder.handle(intent.clone()));
        self.owner.handle_scoped(scope, intent)
    }

    fn handle_output_scoped(
        &self,
        scope: ValidatedCoreCommandScope,
        intent: CommandIntent,
    ) -> CommandOutputFuture {
        drop(self.recorder.handle(intent.clone()));
        self.owner.handle_output_scoped(scope, intent)
    }
}

struct SupportedSpeedtestCapabilities;

impl CapabilityProvider for SupportedSpeedtestCapabilities {
    fn host_kind(&self) -> HostKind {
        HostKind::Desktop
    }

    fn capabilities(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::new(
            HostKind::Desktop,
            1,
            vec![CapabilityStatus {
                capability: Capability::Speedtest,
                availability: Availability::Supported,
            }],
        )
    }
}

struct SupportedAllCoreCapabilities;

impl CoreCapabilityProvider for SupportedAllCoreCapabilities {
    fn matrix_for(
        &self,
        engine_id: &EngineId,
        core_version: Option<&CoreVersion>,
    ) -> Result<CoreCapabilityMatrix, CoreCapabilityProviderError> {
        let scope = CoreCapabilityScope::new(
            engine_id.clone(),
            core_version.cloned(),
            HostKind::Desktop,
            AdapterRevision::new(1),
        );
        CoreCapabilityMatrix::new(
            scope,
            CORE_OPERATIONS
                .iter()
                .copied()
                .map(|operation| {
                    CoreCapabilityEntry::new(
                        operation,
                        EngineCapabilityDecision::Supported,
                        HostCapabilityDecision::Supported,
                        AdapterCapabilityDecision::Supported,
                    )
                })
                .collect(),
        )
        .map_err(|error| CoreCapabilityProviderError::MatrixUnavailable {
            reason: error.to_string(),
        })
    }
}

fn accepted_product_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::IcedDesktop,
        HostKind::Desktop,
        lurker_core_contract::error::Failure::new(
            lurker_core_contract::error::ErrorCode::NotReady,
            "test fixture has not installed page readers",
            true,
        ),
    );
    snapshot.ip_quality = IpQualitySnapshot::default();
    snapshot
}

fn drain_task(task: Task<Message>) {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let Some(mut stream) = into_stream(task) else {
                return;
            };
            while let Some(Action::Output(_)) = stream.next().await {}
        });
}

fn next_snapshot(state: &AppState) -> SurfaceSnapshot {
    let mut snapshot = state
        .surface
        .latest()
        .cloned()
        .expect("accepted owner snapshot");
    snapshot.revision = state.surface.revision() + 1;
    snapshot
}

fn capable_core_application() -> (
    CoreApplication,
    Arc<crate::test_mounts::command_harness::RecordingHandler>,
) {
    let (application, handler) = recording_application();
    let capabilities = CommandApplication::new()
        .with_public_ip_probe(PublicIpProbeApplication::unconfigured())
        .with_ip_quality(IpQualityApplication::new(None))
        .with_host_capabilities(Arc::new(SupportedSpeedtestCapabilities))
        .with_core_capabilities(CoreCapabilityApplication::new(Arc::new(
            SupportedAllCoreCapabilities,
        )));
    application.install_command_handler(Arc::new(RecordingOwnerHandler {
        recorder: handler.clone(),
        owner: capabilities,
    }));
    (application, handler)
}

fn attach_capable_owner(
    state: &mut AppState,
) -> Arc<crate::test_mounts::command_harness::RecordingHandler> {
    let (application, handler) = capable_core_application();
    let mut snapshot = accepted_product_snapshot();
    snapshot.core = application.snapshot();
    snapshot.revision = 1;
    snapshot.generation = snapshot.core.generation;
    state.attach_product_application(application);
    assert!(state.apply_shared_surface_snapshot(snapshot));
    assert!(
        state.command_ingress().is_some(),
        "product command ingress must be bound"
    );
    let ingress = state.command_ingress().expect("product command ingress");
    let outcome = {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async { ingress.execute(CommandIntent::RefreshPublicIpProbe).await })
    };
    if let Err(failure) = outcome.into_unit() {
        panic!("ingress must route the owner command: {failure:?}");
    }
    handler
}

#[test]
fn a_public_ip_refresh_is_owner_scoped_and_reads_back_the_shared_snapshot() {
    let mut state = AppState::empty();
    let handler = attach_capable_owner(&mut state);
    let mut surface = next_snapshot(&state);
    surface.public_ip = PublicIpProbeSnapshot::demo_fixture();
    assert!(state.apply_shared_surface_snapshot(surface));
    drain_task(state.update(Message::FetchIpInfo));
    assert!(
        handler
            .0
            .lock()
            .expect("handler lock")
            .iter()
            .any(|intent| matches!(intent, CommandIntent::RefreshPublicIpProbe)),
        "handler saw {:?}",
        handler.0.lock().expect("handler lock")
    );

    let mut surface = next_snapshot(&state);
    surface.public_ip.status = PublicIpProbeStatus::Probing;
    assert!(state.apply_shared_surface_snapshot(surface));
    assert_eq!(state.diag.public_ip, None);

    let mut surface = next_snapshot(&state);
    surface.public_ip.status = PublicIpProbeStatus::Ready;
    surface.public_ip.ip = Some("198.51.100.9".to_owned());
    surface.public_ip.provider = Some("test-provider".to_owned());
    assert!(state.apply_shared_surface_snapshot(surface));
    assert_eq!(state.diag.public_ip.as_deref(), Some("198.51.100.9"));
    assert_eq!(
        state.diag.public_ip_provider.as_deref(),
        Some("test-provider")
    );
}

#[test]
fn an_ip_quality_refresh_uses_the_typed_owner_command_when_ready() {
    let mut state = AppState::empty();
    let handler = attach_capable_owner(&mut state);
    let mut surface = next_snapshot(&state);
    surface.ip_quality = IpQualitySnapshot::default();
    assert!(state.apply_shared_surface_snapshot(surface));
    drain_task(state.update(Message::RefreshIpQuality));
    assert!(
        handler
            .0
            .lock()
            .expect("handler lock")
            .iter()
            .any(|intent| { matches!(intent, CommandIntent::RefreshIpQuality { ip: None }) })
    );
}

#[test]
fn a_probing_ip_quality_blocks_refresh_intents() {
    let mut state = AppState::empty();
    let handler = attach_capable_owner(&mut state);
    // `attach_capable_owner` already proved that the ingress routes a public
    // IP refresh, so the recording starts with that one entry. A blocked
    // refresh must leave the count unchanged rather than drop it to zero.
    let public_ip_refreshes_after_attach = {
        handler
            .0
            .lock()
            .expect("handler lock")
            .iter()
            .filter(|intent| matches!(intent, CommandIntent::RefreshPublicIpProbe))
            .count()
    };
    let mut surface = next_snapshot(&state);
    surface.ip_quality = IpQualitySnapshot {
        status: IpQualityStatus::Probing,
        ..Default::default()
    };
    assert!(state.apply_shared_surface_snapshot(surface));
    drain_task(state.update(Message::FetchIpInfo));
    drain_task(state.update(Message::RefreshIpQuality));
    assert!(
        handler
            .0
            .lock()
            .expect("handler lock")
            .iter()
            .filter(|intent| matches!(intent, CommandIntent::RefreshPublicIpProbe))
            .count()
            == public_ip_refreshes_after_attach,
        "a probing quality must not add a public IP refresh; handler saw {:?}",
        handler.0.lock().expect("handler lock")
    );
    assert!(
        !handler
            .0
            .lock()
            .expect("handler lock")
            .iter()
            .any(|intent| matches!(intent, CommandIntent::RefreshIpQuality { .. }))
    );
}
