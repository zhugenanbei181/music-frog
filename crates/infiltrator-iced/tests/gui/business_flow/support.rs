//! Shared support for the headless business-journey tests.
//!
//! Journey pattern used throughout (identical to `options_flow_tests.rs`):
//! 1. drive the real `AppState::update()` state machine with user messages,
//! 2. iced `Task`s are lazy in tests — where a journey needs the async leg,
//!    the exact task body (the same product functions, same order) is run on
//!    the test thread via `block_on`, and its result message is fed back
//!    through `update()` (异步结果回灌),
//! 3. every filesystem-touching journey runs inside a [`TempHome`] (global
//!    `infiltrator_platform` home override + mutex) so no test ever touches the
//!    real user directory; remote interactions either fail fast on a closed
//!    localhost port or never run at all.
//!
//! test-intent: behavior

use crate::configs_dir::config_manager;
use crate::state::AppState;
use crate::types::app::ToastStatus;
use crate::types::message::bus::Message;
use infiltrator_composition::mihomo_configuration::profiles_for_mihomo;
use infiltrator_contract::tray_menu::TraySpec;
use infiltrator_desktop::tray::TrayController;
use infiltrator_domain::profiles::ProfileInfo;
use infiltrator_platform::credentials::{
    clear_credential_store_override, set_credential_store_override,
};
use infiltrator_platform::paths::{clear_home_dir_override, set_home_dir_override};
use infiltrator_ports::profile_store::ProfileStore;
use infiltrator_test_support::memory_credential_store::MemoryCredentialStore;
use lurker_core_contract::active_profile_reference::ActiveProfileReferenceWriteAuthorization;
use lurker_core_contract::active_profile_reference::{
    ActiveProfileReferenceCasOutcome, ActiveProfileReferenceTarget,
};
use lurker_core_contract::profile_document_identity::ProfileId;
use std::env::temp_dir;
use std::fs::{create_dir_all, remove_dir_all};
use std::future::Future;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::runtime::Builder;

/// Drive one message through the real state machine and report the work
/// units of the (lazily executed) task so journeys can assert "task armed"
/// (`>= 1`) vs `Task::none()` (`== 0`).
pub fn feed(state: &mut AppState, message: Message) -> usize {
    state.update(message).units()
}

/// Run an async task body synchronously (the iced task itself is dropped).
pub fn block_on<F: Future>(future: F) -> F::Output {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// Fresh production-shaped state: no tray, no runtime, no fixture data.
pub fn fresh_state() -> AppState {
    let (state, _) = AppState::new();
    state
}

/// Read the canonical profile projection through the application facade.
pub fn list_profiles() -> Vec<ProfileInfo> {
    block_on(async {
        let store = config_manager().await.unwrap();
        profiles_for_mihomo(store).list_profiles().await.unwrap()
    })
}

/// Serializes every test that flips the global home override, and provides
/// RAII cleanup. `infiltrator_platform::paths::get_home_dir()` (and therefore
/// `crate::configs_dir`, `VersionManager::new`, settings load/save and the
/// factory-reset paths) resolves to this directory for the journey's
/// duration.
static HOME_LOCK: Mutex<()> = Mutex::new(());

pub struct TempHome {
    dir: PathBuf,
    profile_config_dir: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl TempHome {
    pub fn acquire(tag: &str) -> Self {
        let lock = HOME_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = temp_dir().join(format!(
            "iced-business-{tag}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        create_dir_all(dir.join("configs")).unwrap();
        assert!(
            set_home_dir_override(dir.clone()),
            "home override must install while HOME_LOCK is held"
        );
        assert!(
            set_credential_store_override(Arc::new(MemoryCredentialStore::new())),
            "credential override must install while HOME_LOCK is held"
        );
        let profile_config_dir = block_on(config_manager())
            .expect("Mihomo profile store is available for this temporary home")
            .config_dir();
        Self {
            dir,
            profile_config_dir,
            _lock: lock,
        }
    }

    pub fn configs(&self) -> PathBuf {
        self.dir.join("configs")
    }

    /// Resolved Mihomo namespace returned by the shared profile-store port.
    pub fn profile_config_dir(&self) -> PathBuf {
        self.profile_config_dir.clone()
    }

    /// Save one inactive profile through the typed store and select it by CAS.
    pub fn seed_profile(&self, name: &str, yaml: &str) {
        block_on(async {
            let manager = config_manager().await.unwrap();
            ProfileStore::save_inactive_profile(manager.as_ref(), name, yaml)
                .await
                .unwrap();
            let expected = manager
                .read_active_profile_reference()
                .await
                .expect("read selection before test CAS");
            let target = ActiveProfileReferenceTarget::selected(
                manager.engine_id(),
                ProfileId::new(name).expect("valid test profile ID"),
            );
            match manager
                .compare_and_set_active_profile_reference(
                    expected,
                    target,
                    ActiveProfileReferenceWriteAuthorization::Unowned,
                )
                .await
                .expect("revisioned test selection CAS")
            {
                ActiveProfileReferenceCasOutcome::Committed { .. } => {}
                ActiveProfileReferenceCasOutcome::Stale { expected, observed } => {
                    panic!("test selection unexpectedly stale: {expected:?} -> {observed:?}")
                }
            }
        });
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        clear_home_dir_override();
        clear_credential_store_override();
        let _ = remove_dir_all(&self.dir);
    }
}

impl Deref for TempHome {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.dir
    }
}

/// Counting tray controller: records every spec push so journeys can assert
/// on tray refresh behaviour (throttling, refresh_tray no-panic) without a
/// D-Bus session.
#[derive(Clone)]
pub struct FakeTray {
    count: Arc<AtomicUsize>,
}

impl FakeTray {
    /// Install into the shell domain, replacing the default (absent) tray.
    pub fn install(state: &mut AppState) -> Self {
        let fake = Self {
            count: Arc::new(AtomicUsize::new(0)),
        };
        state.shell.tray_controller = Some(Box::new(fake.clone()));
        fake
    }

    pub fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }
}

impl TrayController for FakeTray {
    fn update_spec(&self, _spec: TraySpec) {
        self.count.fetch_add(1, Ordering::SeqCst);
    }

    fn shutdown(&mut self) {}
}

/// Minimal but valid mihomo document used by the editor/filter/diff journeys.
pub const SAMPLE_PROFILE_YAML: &str = r#"mixed-port: 7890
mode: rule
log-level: info
proxies:
  - name: HK-1
    type: ss
    server: hk.example.com
    port: 8388
    cipher: aes-256-gcm
    password: pw1
  - name: JP-1
    type: ss
    server: jp.example.com
    port: 8388
    cipher: aes-256-gcm
    password: pw2
  - name: US-1
    type: ss
    server: us.example.com
    port: 8388
    cipher: aes-256-gcm
    password: pw3
proxy-groups:
  - name: PROXY
    type: select
    proxies: [HK-1, JP-1, US-1]
rules:
  - MATCH,PROXY
"#;

/// Status of the most recently raised toast (the single toast sink is
/// `Message::ShowToast`).
pub fn last_toast(state: &AppState) -> Option<(String, ToastStatus)> {
    state.shell.toasts.last().cloned()
}

/// Named profile with subscription metadata, for in-memory state domains.
pub fn subscribed_profile(name: &str, active: bool, url: Option<&str>) -> ProfileInfo {
    let mut profile = ProfileInfo {
        name: name.to_string(),
        path: format!("/configs/{name}.yaml"),
        active,
        ..Default::default()
    };
    profile.subscription_url = url.map(str::to_string);
    profile.auto_update_enabled = url.is_some();
    profile.update_interval_hours = url.is_some().then_some(24);
    profile
}
