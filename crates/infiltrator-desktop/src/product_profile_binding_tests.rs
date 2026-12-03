//! Profile-binding tests for the desktop product session.
//!
//! Kept path-mounted so `product.rs` stays inside the 800-line budget.

use super::{
    DesktopProductBackendFactory, DesktopProductSession, DesktopProductSessionState,
    DesktopProductSwitchFailure, ProfileBinding,
};
use crate::composition::DesktopProductBackend;
use async_trait::async_trait;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_application::surface_application::{SurfacePump, UnavailableSurfaceReader};
use infiltrator_composition::tokio_application_runtime;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_ports::active_profile_reference_applier::ActiveProfileReferenceApplier;
use infiltrator_ports::connection::{ConnectionPort, UnsupportedConnectionPort};
use infiltrator_ports::core_lifecycle::CoreLifecyclePort;
use infiltrator_ports::host_runtime::{HostRuntime, TunServiceStatus};
use infiltrator_ports::resources::{CoreResourcePort, UnsupportedCoreResourcePort};
use infiltrator_ports::runtime_configuration::RuntimeConfigurationPorts;
use infiltrator_ports::runtime_http_proxy_endpoint::{
    RuntimeHttpProxyEndpoint, RuntimeHttpProxyEndpointPort,
};
use infiltrator_ports::runtime_stream::{RuntimeStreamPort, UnsupportedRuntimeStreamPort};
use infiltrator_test_support::log_capture_fixtures::LogCaptureProcess;
use infiltrator_test_support::profile_store_fixtures::ProfileStoreCapture;
use infiltrator_test_support::rule_trace_fixtures::RuleTraceStore;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReferenceTarget, ActiveProfileReferenceWriteAuthorization,
};
use lurker_core_contract::capability::Capability;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::{CoreLifecycle, CoreLifecycleSnapshot};
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_ports::core_scope::CoreScopeSource;
use lurker_core_ports::error::PortError;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Builder;

struct TestHostRuntime {
    application: Arc<CoreApplication>,
}

#[async_trait]
impl ActiveProfileReferenceApplier for TestHostRuntime {
    fn engine_id(&self) -> Option<EngineId> {
        CoreLifecyclePort::core_identity(self.application.as_ref()).map(|identity| identity.engine)
    }

    fn core_lifecycle(&self) -> CoreLifecycle {
        CoreLifecyclePort::lifecycle(self.application.as_ref())
    }

    fn write_authorization(&self) -> Result<ActiveProfileReferenceWriteAuthorization, PortError> {
        self.application
            .active_profile_reference_write_authorization()
            .map_err(PortError::Rejected)
    }
}

#[async_trait]
impl RuntimeHttpProxyEndpointPort for TestHostRuntime {
    async fn observe_http_proxy_endpoint(&self) -> Result<RuntimeHttpProxyEndpoint, PortError> {
        Err(PortError::unsupported(
            Capability::SystemProxy,
            "test host does not compose a proxy endpoint",
        ))
    }
}

impl HostRuntime for TestHostRuntime {
    fn controller_url(&self) -> String {
        "http://127.0.0.1:1".to_owned()
    }

    fn core_binary_path(&self) -> PathBuf {
        PathBuf::from("test-core")
    }

    fn tun_service_status(&self) -> TunServiceStatus {
        TunServiceStatus::Unsupported
    }

    fn lifecycle_port(&self) -> Arc<dyn CoreLifecyclePort> {
        Arc::new(self.application.as_ref().clone())
    }

    fn runtime_configuration_ports(&self) -> RuntimeConfigurationPorts {
        RuntimeConfigurationPorts::unsupported()
    }

    fn connection_port(&self) -> Arc<dyn ConnectionPort> {
        Arc::new(UnsupportedConnectionPort)
    }

    fn runtime_stream_port(&self) -> Arc<dyn RuntimeStreamPort> {
        Arc::new(UnsupportedRuntimeStreamPort)
    }

    fn resource_port(&self) -> Arc<dyn CoreResourcePort> {
        Arc::new(UnsupportedCoreResourcePort)
    }

    fn core_scope_source(&self) -> Arc<dyn CoreScopeSource> {
        Arc::new(self.application.as_ref().clone())
    }
}

struct SwitchFactory {
    replacement: Mutex<Option<DesktopProductBackend>>,
}

#[async_trait]
impl DesktopProductBackendFactory for SwitchFactory {
    async fn switch_owner(
        &self,
        _previous_application: Arc<CoreApplication>,
        _target: ActiveProfileReferenceTarget,
        _surface: SurfaceKind,
    ) -> Result<DesktopProductBackend, DesktopProductSwitchFailure> {
        self.replacement
            .lock()
            .expect("take switch replacement")
            .take()
            .ok_or_else(|| {
                DesktopProductSwitchFailure::BeforeReservation(Failure::new(
                    ErrorCode::Internal,
                    "switch replacement was already consumed",
                    false,
                ))
            })
    }

    async fn retry_owner_switch(
        &self,
        _target: ActiveProfileReferenceTarget,
        _old_owner_terminal: &CoreLifecycleSnapshot,
        _surface: SurfaceKind,
    ) -> Result<DesktopProductBackend, DesktopProductSwitchFailure> {
        Err(DesktopProductSwitchFailure::OldOwnerClosed(Failure::new(
            ErrorCode::NotReady,
            "switch factory has no recovery backend",
            false,
        )))
    }
}

struct RecoveringFactory {
    replacement: Mutex<Option<DesktopProductBackend>>,
}

#[async_trait]
impl DesktopProductBackendFactory for RecoveringFactory {
    async fn switch_owner(
        &self,
        _previous_application: Arc<CoreApplication>,
        _target: ActiveProfileReferenceTarget,
        _surface: SurfaceKind,
    ) -> Result<DesktopProductBackend, DesktopProductSwitchFailure> {
        Err(DesktopProductSwitchFailure::OldOwnerClosed(Failure::new(
            ErrorCode::NotReady,
            "injected owner close before recovery",
            true,
        )))
    }

    async fn retry_owner_switch(
        &self,
        _target: ActiveProfileReferenceTarget,
        _old_owner_terminal: &CoreLifecycleSnapshot,
        _surface: SurfaceKind,
    ) -> Result<DesktopProductBackend, DesktopProductSwitchFailure> {
        self.replacement
            .lock()
            .expect("take recovery replacement")
            .take()
            .ok_or_else(|| {
                DesktopProductSwitchFailure::OldOwnerClosed(Failure::new(
                    ErrorCode::Internal,
                    "recovery replacement was already consumed",
                    false,
                ))
            })
    }
}

fn application() -> Arc<CoreApplication> {
    let process = Arc::new(LogCaptureProcess::default());
    Arc::new(CoreApplication::new(
        process.clone(),
        process,
        tokio_application_runtime().expect("create test application runtime"),
    ))
}

fn surface_pump() -> SurfacePump {
    SurfacePump::spawn(
        Arc::new(UnavailableSurfaceReader::new("test surface is unavailable")),
        Duration::from_millis(1),
        tokio_application_runtime().expect("create test surface runtime"),
        SurfaceSnapshot::unavailable(
            SurfaceKind::IcedDesktop,
            HostKind::Desktop,
            Failure::new(ErrorCode::NotReady, "initial test snapshot", true),
        ),
    )
}

fn backend_with_profiles(profiles: ProfileApplication) -> DesktopProductBackend {
    let application = application();
    DesktopProductBackend {
        host_runtime: Arc::new(TestHostRuntime {
            application: Arc::clone(&application),
        }),
        application,
        profiles,
        surface_pump: surface_pump(),
    }
}

fn session_with_profiles(
    profiles: ProfileApplication,
    backend_factory: Arc<dyn DesktopProductBackendFactory>,
) -> DesktopProductSession {
    let backend = backend_with_profiles(profiles);
    DesktopProductSession {
        executor: Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("create session executor"),
        application: backend.application,
        profiles: backend.profiles,
        surface: SurfaceKind::IcedDesktop,
        backend_factory,
        state: DesktopProductSessionState::Open {
            host_runtime: backend.host_runtime,
            pump: backend.surface_pump,
        },
    }
}

fn target() -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(
        EngineId::new("mihomo").expect("test engine ID"),
        ProfileId::new("next").expect("test profile ID"),
    )
}

fn list_names(binding: ProfileBinding) -> Vec<String> {
    let application = binding.into_result().expect("profile binding is bound");
    Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("create profile read runtime")
        .block_on(async {
            application
                .list_profiles()
                .await
                .expect("list profiles")
                .into_iter()
                .map(|profile| profile.name)
                .collect()
        })
}

#[test]
fn bound_session_uses_the_session_profile_application() {
    let session = session_with_profiles(
        ProfileApplication::new(Arc::new(RuleTraceStore::default())),
        Arc::new(SwitchFactory {
            replacement: Mutex::new(None),
        }),
    );

    assert_eq!(
        list_names(session.into_shared().profiles()),
        vec!["trace.yaml"]
    );
}

#[test]
fn unavailable_session_returns_a_typed_failure() {
    let mut session = session_with_profiles(
        ProfileApplication::new(Arc::new(RuleTraceStore::default())),
        Arc::new(SwitchFactory {
            replacement: Mutex::new(None),
        }),
    );
    session.state = DesktopProductSessionState::Closed;

    match session.into_shared().profiles() {
        ProfileBinding::Unavailable(failure) => {
            assert_eq!(failure.code, ErrorCode::NotReady);
        }
        ProfileBinding::Bound(_) => panic!("closed session must not publish a profile binding"),
    }
}

#[test]
fn engine_switch_refreshes_the_profile_binding() {
    let replacement = backend_with_profiles(ProfileApplication::new(Arc::new(
        ProfileStoreCapture::new(),
    )));
    let mut session = session_with_profiles(
        ProfileApplication::new(Arc::new(RuleTraceStore::default())),
        Arc::new(SwitchFactory {
            replacement: Mutex::new(Some(replacement)),
        }),
    );

    session
        .switch_engine_profile(target())
        .expect("engine switch uses the replacement backend");

    assert!(
        list_names(session.into_shared().profiles())
            .iter()
            .any(|name| name == "capture-profile")
    );
}

#[test]
fn recovery_refreshes_the_profile_binding() {
    let replacement = backend_with_profiles(ProfileApplication::new(Arc::new(
        ProfileStoreCapture::new(),
    )));
    let mut session = session_with_profiles(
        ProfileApplication::new(Arc::new(RuleTraceStore::default())),
        Arc::new(RecoveringFactory {
            replacement: Mutex::new(Some(replacement)),
        }),
    );

    assert!(matches!(
        session.switch_engine_profile(target()),
        Err(DesktopProductSwitchFailure::OldOwnerClosed(_))
    ));
    session
        .retry_owner_switch()
        .expect("recovery uses the replacement backend");

    assert!(
        list_names(session.into_shared().profiles())
            .iter()
            .any(|name| name == "capture-profile")
    );
}
