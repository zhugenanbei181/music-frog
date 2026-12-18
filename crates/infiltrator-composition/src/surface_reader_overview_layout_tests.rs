//! Behavior test for the shared Overview card-order owner.
//!
//! The command handler and the surface reader must observe one owner: a
//! card move submitted by a surface is the order the next snapshot
//! publishes.

use super::*;
use async_trait::async_trait;
use infiltrator_application::command_application::CommandApplication;
use infiltrator_application::core_application::CoreApplication;
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::overview_layout::{OverviewCardKind, OverviewCardMoveDirection};
use infiltrator_ports::application_runtime::{
    ApplicationFuture, ApplicationRuntime, ApplicationSleep,
};
use lurker_core_contract::core_process::CoreProcessStartContext;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_ports::core_process::{CoreProcess, CoreReadiness};
use lurker_core_ports::error::PortError;
use std::time::Duration;
use tokio::runtime::Builder;
use tokio::time::sleep;

struct OverviewLayoutTestRuntime;

impl ApplicationRuntime for OverviewLayoutTestRuntime {
    fn block_on(&self, future: ApplicationFuture) {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future);
    }

    fn sleep(&self, duration: Duration) -> ApplicationSleep<'_> {
        Box::pin(sleep(duration))
    }
}

struct ScopedProcess;

#[async_trait]
impl CoreProcess for ScopedProcess {
    fn core_identity(&self) -> Option<CoreIdentity> {
        Some(CoreIdentity::new(
            EngineId::new("concord").expect("test engine ID"),
            CoreInstanceId::new("overview-layout-readback").expect("test instance ID"),
            None,
        ))
    }

    async fn start(&self, _context: CoreProcessStartContext) -> Result<(), PortError> {
        Ok(())
    }

    async fn stop(&self) -> Result<(), PortError> {
        Ok(())
    }

    async fn status(&self) -> Result<CoreLifecycle, PortError> {
        Ok(CoreLifecycle::Ready)
    }

    fn controller_endpoint(&self) -> Option<String> {
        None
    }
}

struct ReadyReadiness;

#[async_trait]
impl CoreReadiness for ReadyReadiness {
    async fn probe(&self) -> Result<String, PortError> {
        Ok("ready".to_owned())
    }
}

#[tokio::test]
async fn the_surface_reads_the_card_order_the_command_handler_mutated() {
    let core = Arc::new(CoreApplication::new(
        Arc::new(ScopedProcess),
        Arc::new(ReadyReadiness),
        Arc::new(OverviewLayoutTestRuntime),
    ));
    install_lifecycle_capabilities(&core);
    core.install_command_handler(Arc::new(
        CommandApplication::new().with_overview_layout(core.overview_layout_application()),
    ));
    let reader =
        ProductSurfaceReader::new(core.clone(), SurfaceKind::BevyDesktop, HostKind::Desktop);

    let before = reader.read().await.expect("initial surface read");
    assert_eq!(
        before.overview_layout.order,
        OverviewCardKind::DEFAULT_ORDER.to_vec()
    );

    test_execute_result_at_current_scope(
        &core,
        CommandIntent::MoveOverviewCard {
            kind: OverviewCardKind::Metrics,
            direction: OverviewCardMoveDirection::Up,
        },
    )
    .await
    .into_output()
    .expect("the typed card move reaches the owner")
    .into_overview_layout()
    .expect("the owner answers with its layout");

    let after = reader.read().await.expect("terminal surface read");
    assert_eq!(after.overview_layout.order[0], OverviewCardKind::Metrics);
    assert_eq!(after.overview_layout.order[1], OverviewCardKind::Traffic);
    assert!(after.overview_layout.is_customized);
}
