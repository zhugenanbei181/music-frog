//! test-intent: behavior
//! The software Platform mounts the real product and runs its owner worker.
//! The import source and the entire owner are synthetic; no adapters or network run.
#![cfg(target_os = "linux")]

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::profile_import::ProfileImportNetworkPolicy;
use infiltrator_contract::subscription_import::SubscriptionImportChannel;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{ProfilesPageSnapshot, SurfaceSnapshot};
use infiltrator_slint::age_action::execute_slint_age_action;
use infiltrator_slint::{
    AppWindow, LumenTheme, SlintAction, SlintProductHost, run_with_host_prepared,
};
use lurker_core_contract::error::{ErrorCode, Failure, FailureReason};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::PageData;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{
    EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent, set_platform,
    update_timers_and_animations,
};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, PlatformError};
use std::cell::OnceCell;
use std::env::{current_exe, var_os};
use std::mem::take;
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TEST: &str = "add_url_rejections_stay_in_the_sheet_and_show_only_safe_diagnostics";
const LATE_SUCCESS_TEST: &str = "dismissed_import_success_does_not_close_a_new_draft";
const NEXT_NAME: &str = "Another synthetic subscription";
const NEXT_URL: &str = "https://subscription.fixture.invalid/profiles/second";
const CHILD: &str = "MUSICFROG_TEST_ADD_URL_NOTICE_CHILD";
const NAME: &str = "Synthetic new subscription";
const MARKER: &str = "inert-fixture-marker-5e4";
const URL: &str =
    "https://subscription.fixture.invalid/profiles/new?token=inert-fixture-marker-5e4";
const EXISTING: &str = "local-fixture";
const SIZE: (u32, u32) = (1180, 780);
const WAIT: Duration = Duration::from_secs(6);

#[derive(Default)]
struct Owner {
    late_success: bool,
    publish_next: AtomicBool,
    attempts: AtomicUsize,
    finished: AtomicUsize,
    release_late: (Mutex<bool>, Condvar),
}

impl SlintProductHost for Owner {
    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::SlintDesktop
    }

    fn read_snapshot(&self) -> Result<SurfaceSnapshot, Failure> {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::SlintDesktop,
            HostKind::Desktop,
            Failure::unsupported("isolated fake import owner"),
        );
        snapshot.failure = None;
        snapshot.core.failure = None;
        snapshot.core.identity = Some(CoreIdentity::new(
            EngineId::mihomo(),
            CoreInstanceId::new("add-url-fixture").unwrap(),
            None,
        ));
        snapshot.core.generation = 3;
        snapshot.core.revision = 11 + self.finished.load(Ordering::SeqCst) as u64;
        snapshot.language_settings.preference = Some(LanguagePreference::English);
        let finished = self.finished.load(Ordering::SeqCst);
        let mut rows = vec![serde_json::json!({
            "id": EXISTING,
            "name": catalog_name(finished),
            "url": "",
            "updated_at": "",
            "is_active": true,
            "write_protection": "editable"
        })];
        if self.late_success {
            let available = if self.publish_next.load(Ordering::SeqCst) {
                finished
            } else {
                finished.min(1)
            };
            for id in [NAME, NEXT_NAME].into_iter().take(available) {
                rows.push(serde_json::json!({
                    "id": id,
                    "name": id,
                    "url": "",
                    "updated_at": "",
                    "is_active": false,
                    "write_protection": "editable"
                }));
            }
        }
        let profiles: ProfilesPageSnapshot = serde_json::from_value(serde_json::json!({
            "profiles": rows,
            "auto_update_interval_hours": 24,
            "updating": false
        }))
        .expect("valid local-only profile fixture");
        snapshot.pages.profiles = PageData::ready(profiles);
        Ok(snapshot)
    }

    fn execute(
        &self,
        rendered: Option<&SurfaceSnapshot>,
        action: SlintAction,
    ) -> Result<(), Failure> {
        match action {
            SlintAction::ImportEncryptedSubscription { .. } => {
                // Exercise the product's own URL-to-command conversion, then
                // stop at this fake's typed CommandIntent, never a downloader.
                execute_slint_age_action(self, rendered, action)
            }
            SlintAction::Command(CommandIntent::ImportSubscription {
                profile_id,
                channel: SubscriptionImportChannel::Url,
                source,
                network_policy: ProfileImportNetworkPolicy::Direct,
            }) if (profile_id == NAME && source == URL)
                || (self.late_success && profile_id == NEXT_NAME && source == NEXT_URL) =>
            {
                let ordinal = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
                if (self.late_success && ordinal == 1) || (!self.late_success && ordinal == 2) {
                    let (release, wake) = &self.release_late;
                    let (released, _) = wake
                        .wait_timeout_while(release.lock().unwrap(), WAIT, |allowed| !*allowed)
                        .unwrap();
                    assert!(*released, "test never released the deferred result");
                }
                if self.late_success {
                    assert!(matches!(
                        (ordinal, profile_id.as_str()),
                        (1, NAME) | (2, NEXT_NAME)
                    ));
                    self.finished.store(ordinal, Ordering::SeqCst);
                    return Ok(());
                }
                let opaque = "adapter detail containing inert-fixture-marker-5e4";
                let failure = if ordinal == 1 {
                    Failure::new(ErrorCode::Configuration, opaque, false).with_reason(
                        FailureReason::YamlSyntax {
                            line: 23,
                            column: 9,
                        },
                    )
                } else {
                    assert_eq!(ordinal, 2, "an unexpected repeat reached the owner");
                    Failure::new(ErrorCode::Network, opaque, true)
                };
                self.finished.store(ordinal, Ordering::SeqCst);
                Err(failure)
            }
            _ => panic!("unexpected action reached the isolated import owner"),
        }
    }
}

fn catalog_name(finished: usize) -> &'static str {
    match finished {
        0 => "Catalog before refusal",
        1 => "Catalog after first refusal",
        _ => "Catalog after deferred refusal",
    }
}

type Pending = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

#[derive(Clone)]
struct Proxy(Pending);

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }

    fn invoke_from_event_loop(
        &self,
        event: Box<dyn FnOnce() + Send>,
    ) -> Result<(), slint::EventLoopError> {
        self.0.lock().unwrap().push(event);
        Ok(())
    }
}

struct SoftwarePlatform {
    app: Rc<OnceCell<slint::Weak<AppWindow>>>,
    pending: Proxy,
    owner: Arc<Owner>,
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(self.pending.clone()))
    }

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        let app = self.app.get().unwrap().upgrade().unwrap();
        app.window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));
        if self.owner.late_success {
            self.replay_late_success(&app);
        } else {
            self.replay(&app);
        }
        Ok(())
    }
}

impl SoftwarePlatform {
    fn until(&self, app: &AppWindow, label: &str, condition: impl Fn() -> bool) {
        let end = Instant::now() + WAIT;
        loop {
            update_timers_and_animations();
            let scheduled = take(&mut *self.pending.0.lock().unwrap());
            for event in scheduled {
                event();
            }
            app.window().take_snapshot().unwrap();
            if condition() {
                return;
            }
            assert!(Instant::now() < end, "unobserved fixture step: {label}");
            thread::sleep(Duration::from_millis(12));
        }
    }

    fn catalog(&self, app: &AppWindow, finished: usize) {
        self.until(app, catalog_name(finished), || {
            let profiles = app.get_profiles();
            profiles.row_count() == 1
                && profiles.row_data(0).is_some_and(|card| {
                    card.id == EXISTING && card.name == catalog_name(finished) && card.current
                })
        });
    }

    // The starting route is Config. Opening uses the actual header pointer,
    // while the worker always receives the production Add callback.
    fn open_url_sheet(&self, app: &AppWindow) {
        assert_eq!(app.get_page(), "Config");
        assert!(!app.get_compact_layout(), "desktop header must be mounted");
        let body = app.get_capture_page_clip();
        let theme = app.global::<LumenTheme>();
        click(
            app,
            body.left + body.width - theme.get_page_padding() - 52.,
            body.top - 28.,
        );
        self.until(app, "settled Add URL sheet and its geometry", || {
            app.get_profile_add_open()
                && app.get_profile_add_kind_index() == 0
                && (app.get_capture_bounds_width() - 640.).abs() < 2.
                && (app.get_capture_bounds_y() + app.get_capture_bounds_height() - SIZE.1 as f32)
                    .abs()
                    < 2.
        });
        assert!(app.get_profile_url().is_empty() && app.get_profile_name().is_empty());
        assert!(app.get_profile_age_key().is_empty());
    }

    fn prepare_request(&self, app: &AppWindow) {
        self.open_url_sheet(app);
        // Only seed the draft; use the registered Add action and product
        // EventLoopProxy for all command routing and notice projection.
        // This test does not claim popup pointer activation or OS typing.
        app.set_profile_name(NAME.into());
        app.set_profile_url(URL.into());
        app.invoke_add_url_profile(
            app.get_profile_name(),
            app.get_profile_url(),
            app.get_profile_age_key(),
        );
    }

    fn replay_late_success(&self, app: &AppWindow) {
        self.catalog(app, 0);
        self.prepare_request(app);
        self.until(app, "earlier import entered the worker", || {
            self.owner.attempts.load(Ordering::SeqCst) == 1
        });
        app.invoke_go_back();
        self.until(app, "Back dismissed the earlier sheet", || {
            !app.get_profile_add_open() && app.get_profile_name().is_empty()
        });

        self.open_url_sheet(app);
        app.set_profile_name(NEXT_NAME.into());
        app.set_profile_url(NEXT_URL.into());
        assert_eq!(self.owner.finished.load(Ordering::SeqCst), 0);
        {
            let (release, wake) = &self.owner.release_late;
            *release.lock().unwrap() = true;
            wake.notify_one();
        }
        self.until(app, "catalog displays the earlier imported profile", || {
            app.get_profiles().iter().any(|row| row.id == NAME)
        });
        assert_eq!(self.owner.attempts.load(Ordering::SeqCst), 1);
        assert!(
            app.get_profile_add_open()
                && app.get_profile_name() == NEXT_NAME
                && app.get_profile_url() == NEXT_URL,
            "the earlier successful import erased the new unsent sheet: open={}, name_retained={}, source_retained={}",
            app.get_profile_add_open(),
            app.get_profile_name() == NEXT_NAME,
            app.get_profile_url() == NEXT_URL,
        );
        app.invoke_add_url_profile(
            app.get_profile_name(),
            app.get_profile_url(),
            app.get_profile_age_key(),
        );
        self.until(
            app,
            "new owner receipt arrived without its catalog publication",
            || {
                app.get_profiles()
                    .iter()
                    .any(|row| row.id == EXISTING && row.name == catalog_name(2))
            },
        );
        assert_eq!(self.owner.attempts.load(Ordering::SeqCst), 2);
        assert!(
            app.get_profile_add_open()
                && app.get_profile_name() == NEXT_NAME
                && app.get_profile_url() == NEXT_URL
                && !app.get_profiles().iter().any(|row| row.id == NEXT_NAME),
            "a typed successful command is not its own catalog publication",
        );
        self.owner.publish_next.store(true, Ordering::SeqCst);
        self.until(
            app,
            "the new import's own readback closes its own sheet",
            || {
                !app.get_profile_add_open()
                    && app.get_profiles().iter().any(|row| row.id == NEXT_NAME)
            },
        );
        assert_eq!(self.owner.attempts.load(Ordering::SeqCst), 2);
    }

    fn replay(&self, app: &AppWindow) {
        self.catalog(app, 0);
        self.prepare_request(app);
        self.until(app, "first typed import reached the owner", || {
            self.owner.attempts.load(Ordering::SeqCst) == 1
        });
        self.catalog(app, 1);
        assert!(
            app.get_profile_add_open(),
            "owner refusal must leave the draft editable"
        );
        assert!(
            app.get_profile_url() == URL,
            "the exact input must remain available in its field"
        );
        let first_notice = app.get_visible_notice();
        let in_sheet_opaque = first_notice.contains(MARKER);
        let yaml_position = first_notice == "YAML syntax error at line 23, column 9";
        app.invoke_go_back();
        self.until(
            app,
            "the actual Back handler cleared the first draft",
            || {
                !app.get_profile_add_open()
                    && app.get_profile_url().is_empty()
                    && app.get_profile_name().is_empty()
            },
        );
        let after_cancel_has_marker = app.get_visible_notice().contains(MARKER);
        assert_eq!(
            self.owner.attempts.load(Ordering::SeqCst),
            1,
            "Cancel submitted an import"
        );

        self.prepare_request(app);
        self.until(app, "deferred import reached the same worker", || {
            self.owner.attempts.load(Ordering::SeqCst) == 2
        });
        app.invoke_go_back();
        self.until(
            app,
            "the actual Back handler preceded the deferred owner refusal",
            || !app.get_profile_add_open() && app.get_profile_url().is_empty(),
        );
        assert_eq!(self.owner.finished.load(Ordering::SeqCst), 1);
        let before_late = app.get_visible_notice();
        {
            let (release, wake) = &self.owner.release_late;
            *release.lock().unwrap() = true;
            wake.notify_one();
        }
        self.catalog(app, 2);
        assert!(!app.get_profile_add_open());
        assert_eq!(self.owner.attempts.load(Ordering::SeqCst), 2);
        let after_late = app.get_visible_notice();
        // The owner published a post-refusal catalog through the same worker,
        // so this checks the displayed banner after the real result is routed.
        assert!(
            !in_sheet_opaque
                && yaml_position
                && !after_cancel_has_marker
                && after_late == before_late,
            "import notices must be sheet-local and typed: raw in sheet={in_sheet_opaque}; YAML position shown={yaml_position}; raw after regular Cancel={after_cancel_has_marker}; global banner changed by late refusal={}; raw late={}",
            after_late != before_late,
            after_late.contains(MARKER)
        );
    }
}

fn click(app: &AppWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    let window = app.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    update_timers_and_animations();
}

#[test]
fn add_url_rejections_stay_in_the_sheet_and_show_only_safe_diagnostics() {
    run_software_replay(TEST, false);
}

#[test]
fn dismissed_import_success_does_not_close_a_new_draft() {
    run_software_replay(LATE_SUCCESS_TEST, true);
}

fn run_software_replay(test: &str, late_success: bool) {
    if var_os(CHILD).is_none() {
        // Set the platform override only in this subprocess; never mutate
        // the parallel test runner's environment or access its desktop.
        let child = Command::new(current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(CHILD, "1")
            .env("SLINT_BACKEND", "software")
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "software fixture child failed:\n{}\n{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        return;
    }
    let owner = Arc::new(Owner {
        late_success,
        ..Owner::default()
    });
    let app = Rc::new(OnceCell::new());
    set_platform(Box::new(SoftwarePlatform {
        app: Rc::clone(&app),
        pending: Proxy(Arc::default()),
        owner: Arc::clone(&owner),
    }))
    .unwrap();
    run_with_host_prepared(owner, |window, _| {
        window.window().set_size(PhysicalSize::new(SIZE.0, SIZE.1));
        window.set_page("Config".into());
        assert!(app.set(window.as_weak()).is_ok());
    })
    .unwrap();
}
