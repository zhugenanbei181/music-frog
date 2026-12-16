//! test-intent: behavior
//! Opt-in real-binary test of the common NSH and Slint desktop session API.
//! This test binary owns its home/keyring overrides. No system proxy, TUN,
//! subscription, public controller, or external proxy target is required.

use infiltrator_application::profile_application::ProfileApplication;
use infiltrator_composition::concord::binary::ConcordBinary;
use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::command_output::CommandOutput;
use infiltrator_contract::core_capabilities::EngineBinaryTarget;
use infiltrator_contract::core_identity::CoreCommandRequest;
use infiltrator_contract::surface::SurfaceKind;
use infiltrator_core::settings_io::app_config_manager;
use infiltrator_desktop::product::{
    DesktopProductSession, DesktopProductSessionAction, DesktopProductSessionAvailability,
    DesktopProductSessionBinding,
};
use infiltrator_desktop::storage::engine_profile_stores;
use infiltrator_platform::credentials::set_credential_store_override;
use infiltrator_platform::paths::set_home_dir_override;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceTarget;
use lurker_core_contract::identity::EngineId;
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::outbound::inventory::{OutboundInventoryState, OutboundSelectionState};
use lurker_core_contract::outbound::probe::OutboundSelectionRequest;
use lurker_core_contract::profile_document_identity::ProfileId;
use lurker_core_contract::routing_intent::RoutingIntent;
use std::env;
use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tokio::runtime::Builder;
use tokio::runtime::Runtime;

const PROFILE: &str = r#"allow-lan: false
bind-address: 127.0.0.1
log-level: silent
mode: rule
proxy-groups:
  - name: Switch
    type: select
    proxies: [DIRECT, REJECT]
rules: ["MATCH,Switch"]
"#;

#[test]
#[ignore = "set CONCORD_TEST_BINARY to the pinned standalone executable"]
fn desktop_surfaces_preserve_concord_owner_boundaries() -> anyhow::Result<()> {
    let fixture = env::var_os("CONCORD_TEST_BINARY").expect("missing CONCORD_TEST_BINARY");
    assert!(env::var_os("INFILTRATOR_CONFIGS_DIR").is_none());
    let home = tempfile::tempdir()?;
    assert!(set_home_dir_override(home.path().to_owned()));
    assert!(set_credential_store_override(Arc::new(
        MemoryCredentialStore::new()
    )));
    let executable = ConcordBinary::new(home.path().to_owned()).path()?;
    fs::create_dir_all(executable.parent().unwrap())?;
    fs::copy(fixture, executable)?;

    let rt = Builder::new_current_thread().enable_all().build()?;
    rt.block_on(async {
        let manager = Arc::new(app_config_manager().await?);
        manager.migrate_legacy_mihomo_selection().await?;
        let stores = engine_profile_stores(manager)?;
        let profiles = ProfileApplication::new(stores.for_engine(&EngineId::concord())?);
        profiles.save_profile("first", PROFILE).await?;
        profiles
            .save_profile("second", &PROFILE.replace("Switch", "Second"))
            .await?;
        profiles.select_profile("first").await?;
        Ok::<_, anyhow::Error>(())
    })?;
    for (surface, next) in [
        (SurfaceKind::NshDesktop, "second"),
        (SurfaceKind::SlintDesktop, "first"),
    ] {
        let session = DesktopProductSession::open(surface)?.into_shared();
        let initial = session.binding()?;
        assert_eq!(initial.lifecycle.lifecycle, CoreLifecycle::Stopped);
        let running = session.apply(DesktopProductSessionAction::StartCore)?;
        assert_concord_running(&running);
        if EngineBinaryTarget::current() == EngineBinaryTarget::X86_64UnknownLinuxGnu {
            exercise_controls(
                &rt,
                &running,
                if next == "second" { "Switch" } else { "Second" },
            );
        }

        // A missing document is rejected without terminating the current process.
        let missing = target("missing");
        assert!(
            session
                .apply(DesktopProductSessionAction::SelectProfile(missing))
                .is_err()
        );
        assert_eq!(
            session.binding()?.lifecycle.identity,
            running.lifecycle.identity
        );
        assert_concord_running(&session.binding()?);

        let changed = session.apply(DesktopProductSessionAction::SelectProfile(target(next)))?;
        assert_concord_running(&changed);
        assert!(
            !changed
                .lifecycle
                .identity
                .as_ref()
                .unwrap()
                .same_instance(running.lifecycle.identity.as_ref().unwrap())
        );
        assert_eq!(rt.block_on(changed.profiles.current_profile())?, next);
        let stopped = session.apply(DesktopProductSessionAction::StopCore)?;
        assert_eq!(stopped.lifecycle.lifecycle, CoreLifecycle::Stopped);
        session.close()?;
        assert_eq!(
            session.availability()?,
            DesktopProductSessionAvailability::Closed
        );
    }
    Ok(())
}

fn target(name: &str) -> ActiveProfileReferenceTarget {
    ActiveProfileReferenceTarget::selected(EngineId::concord(), ProfileId::new(name).unwrap())
}

fn assert_concord_running(binding: &DesktopProductSessionBinding) {
    assert_eq!(
        binding.lifecycle.identity.as_ref().unwrap().engine,
        EngineId::concord()
    );
    assert!(matches!(
        binding.lifecycle.lifecycle,
        CoreLifecycle::Ready | CoreLifecycle::Running
    ));
    assert_eq!(
        binding
            .lifecycle
            .identity
            .as_ref()
            .unwrap()
            .version
            .as_ref()
            .map(|version| version.raw()),
        Some("v0.1.0")
    );
}

fn exercise_controls(rt: &Runtime, binding: &DesktopProductSessionBinding, selector: &str) {
    let scope = binding.application.snapshot().scope().unwrap();
    let execute = |intent| {
        let outcome = rt.block_on(binding.application.execute_scoped(CoreCommandRequest {
            scope: scope.clone(),
            intent,
        }));
        match outcome.result {
            CommandResult::Produced { output, .. } => *output,
            other => panic!("expected owner-authorized command output, got {other:?}"),
        }
    };

    // Start from the exact inventory and revision seen by the surface, not a
    // new controller client. No listener or remote proxy is used by this test.
    let deadline = Instant::now() + Duration::from_secs(8);
    let inventory = loop {
        let page = binding.surface_pump.current().outbound_inventory;
        if let Some(snapshot) = page.data
            && snapshot.scope() == &scope
            && matches!(snapshot.inventory(), OutboundInventoryState::Ready { .. })
        {
            break snapshot;
        }
        assert!(
            Instant::now() < deadline,
            "surface inventory absent: {:?}",
            page.status
        );
        thread::sleep(Duration::from_millis(80));
    };
    let OutboundInventoryState::Ready { collections, .. } = inventory.inventory() else {
        panic!("missing outbound groups")
    };
    let group = collections
        .iter()
        .find(|group| group.id.value() == selector)
        .unwrap();
    let member = group
        .member_ids
        .iter()
        .find(|id| id.value() == "REJECT")
        .unwrap()
        .clone();
    let request =
        OutboundSelectionRequest::new(group.id.clone(), member.clone(), inventory.revision())
            .unwrap();
    let CommandOutput::OutboundInventory(response) =
        execute(CommandIntent::SelectOutbound { request })
    else {
        panic!("missing authoritative selection readback")
    };
    let OutboundInventoryState::Ready { collections, .. } = response.inventory() else {
        panic!("missing outbound inventory after selection")
    };
    assert_eq!(
        collections
            .iter()
            .find(|entry| entry.id == group.id)
            .unwrap()
            .selection,
        OutboundSelectionState::Ready { selected: member }
    );
    let intent = RoutingIntent::BypassProxy;
    assert_eq!(
        execute(CommandIntent::SetRoutingIntent {
            intent: intent.clone()
        }),
        CommandOutput::RoutingIntentApplied { observed: intent },
    );
}
