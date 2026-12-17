//! Regression for the production Config card -> actions -> settings popup.
//! A synthetic owner snapshot drives the real Slint tree. Pointer and key
//! events reach the mounted controls, not a shortcut Rust callback.
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::{ProfilesPageSnapshot, SurfaceSnapshot};
use infiltrator_slint::age_action::execute_slint_age_action;
use infiltrator_slint::surface::harness::{SurfaceHarness, SurfaceOutcome};
use infiltrator_slint::{AppWindow, LumenTheme, SlintAction, SlintProductHost};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::{PageData, PageStatus};
use serde_json::json;
use slint::platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, SharedString};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

const WIDTH: u32 = 390;
const HEIGHT: u32 = 740;
const ID: &str = "settings-fixture";
const ORIGINAL_NAME: &str = "Synthetic Juniper";
const URL_A: &str = "https://fixture-user:fixture-pass@first.example.test/fixture-path?opaque=fixture-query#fixture-fragment";
const URL_B: &str = "https://second.example.test/fixture-next?opaque=fixture-replacement";
const FIRST_ORIGIN: &str = "https://first.example.test/…";

fn snapshot(owner: &str, source: &str) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::SlintDesktop,
        HostKind::Desktop,
        Failure::unsupported("synthetic profile settings fixture"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new(owner).unwrap(),
        None,
    ));
    snapshot.core.generation = 11;
    snapshot.core.lifecycle = CoreLifecycle::Stopped;
    snapshot.core.failure = None;
    let page: ProfilesPageSnapshot = serde_json::from_value(json!({
        "profiles": [{
            "id": ID,
            "name": ORIGINAL_NAME,
            "url": source,
            "is_active": true,
            "updated_at": "",
            "write_protection": "remote_subscription",
            "auto_update_enabled": true,
            "update_interval_hours": 12
        }],
        "auto_update_interval_hours": 24,
        "updating": false
    }))
    .expect("synthetic profile fixture");
    snapshot.pages.profiles = PageData::ready(page);
    snapshot
}

fn start() -> SurfaceHarness {
    let surface = SurfaceHarness::new(None).unwrap();
    let app = surface.window();
    app.show().unwrap();
    app.window().set_size(PhysicalSize::new(WIDTH, HEIGHT));
    app.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    update_timers_and_animations();
    surface.publish_snapshot(snapshot("origin-owner", URL_A));
    // Start this replay from Config; the tested gestures begin on its real card.
    app.set_page("Config".into());
    surface.navigate("Config");
    settle(&surface);
    assert!(app.get_compact_layout() && app.get_page() == "Config");
    assert!(
        app.get_profiles()
            .row_data(0)
            .is_some_and(|card| card.id == ID && card.current)
    );
    surface
}

fn settle(surface: &SurfaceHarness) {
    // MaterialBottomSheet starts its slide on its own timer. Paint the
    // settled real tree before clicking wherever the widgets now are.
    for _ in 0..4 {
        surface.run_pending_events();
        thread::sleep(Duration::from_millis(85));
        update_timers_and_animations();
        surface.window().window().take_snapshot().unwrap();
    }
}

fn click(surface: &SurfaceHarness, x: f32, y: f32) -> SurfaceOutcome {
    surface.drive_window(|app| pointer(app, x, y))
}

fn pointer(app: &AppWindow, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    update_timers_and_animations();
}

fn key(app: &AppWindow, text: impl Into<SharedString>) {
    let text = text.into();
    app.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    update_timers_and_animations();
}

fn open_settings(surface: &SurfaceHarness) {
    let app = surface.window();
    let page = app.get_capture_page_clip();
    let theme = app.global::<LumenTheme>();
    let card_y =
        page.top + theme.get_page_header_height() + theme.get_space_mobile_card_gap() + 30.;
    click(surface, page.left + page.width / 2., card_y);
    settle(surface);
    assert!(
        app.get_profile_action_open(),
        "click did not open the Config card's action sheet"
    );
    assert_eq!(app.get_profile_action_id(), ID);

    // Third action, after Edit and Refresh, in the 280pt action sheet.
    click(surface, WIDTH as f32 / 2., HEIGHT as f32 - 64.);
    settle(surface);
    assert_eq!(
        app.get_profile_settings_id(),
        ID,
        "click did not open the real subscription settings sheet"
    );
}

fn edit_name(surface: &SurfaceHarness) -> String {
    let app = surface.window();
    click(surface, 230., HEIGHT as f32 - 376.);
    key(app, Key::End);
    key(app, "X");
    let edited = app.get_profile_settings_name().to_string();
    assert_ne!(
        edited, ORIGINAL_NAME,
        "keyboard did not reach the name field in the sheet"
    );
    edited
}

fn cancel_settings(surface: &SurfaceHarness) -> SurfaceOutcome {
    click(surface, 58., HEIGHT as f32 - 488.)
}

fn save_settings(surface: &SurfaceHarness) -> SurfaceOutcome {
    click(surface, WIDTH as f32 - 58., HEIGHT as f32 - 488.)
}

fn assert_no_actions(outcome: SurfaceOutcome) {
    let actions = match outcome {
        SurfaceOutcome::Dispatched(actions) | SurfaceOutcome::Rejected { actions, .. } => actions,
    };
    assert!(actions.is_empty(), "this gesture routed a settings write");
}

#[test]
fn the_card_settings_sheet_does_not_prefill_the_saved_subscription_source() {
    let surface = start();
    open_settings(&surface);
    let app = surface.window();
    assert!(
        app.get_profile_settings_url().is_empty(),
        "the mounted subscription input was prefilled with a saved source"
    );
    assert_eq!(app.get_profile_settings_location(), FIRST_ORIGIN);
}

#[test]
fn cancel_erases_the_card_sheet_draft_without_dispatching() {
    let surface = start();
    open_settings(&surface);
    edit_name(&surface);
    assert_no_actions(cancel_settings(&surface));
    settle(&surface);
    let app = surface.window();
    assert!(
        app.get_profile_settings_id().is_empty(),
        "cancel did not close the native sheet"
    );
    assert!(
        app.get_profile_settings_url().is_empty() && app.get_profile_settings_name().is_empty(),
        "cancel left a hidden settings draft"
    );
    open_settings(&surface);
    assert_eq!(app.get_profile_settings_name(), ORIGINAL_NAME);
    assert!(app.get_profile_settings_url().is_empty());
}

#[test]
fn a_same_id_replacement_owner_cannot_receive_the_open_cards_draft() {
    let surface = start();
    open_settings(&surface);
    edit_name(&surface);
    surface.publish_snapshot(snapshot("replacement-owner", URL_B));
    settle(&surface);

    assert_no_actions(save_settings(&surface));
    assert!(
        surface.window().get_profile_settings_id().is_empty(),
        "the obsolete owner sheet remains open"
    );
    settle(&surface);
    open_settings(&surface);
    assert_eq!(surface.window().get_profile_settings_name(), ORIGINAL_NAME);
    assert!(surface.window().get_profile_settings_url().is_empty());
}

#[test]
fn a_failed_catalog_read_disables_saving_even_if_old_data_is_attached() {
    let surface = start();
    open_settings(&surface);
    edit_name(&surface);
    let mut unreadable = snapshot("origin-owner", URL_A);
    unreadable.pages.profiles.status = PageStatus::Failed {
        failure: Failure::new(ErrorCode::Storage, "synthetic read failure", true),
    };
    surface.publish_snapshot(unreadable);
    settle(&surface);
    assert_no_actions(save_settings(&surface));
}

#[test]
fn renaming_through_the_native_sheet_routes_only_a_rename() {
    let surface = start();
    open_settings(&surface);
    let name = edit_name(&surface);
    let outcome = save_settings(&surface);
    assert!(
        matches!(
            outcome,
            SurfaceOutcome::Dispatched(actions) if matches!(
                actions.as_slice(),
                [SlintAction::Command(CommandIntent::RenameProfile { profile_id, name: sent })]
                    if profile_id == ID && sent == &name
            )
        ),
        "the save did not route exactly the typed rename without a URL"
    );
}

struct Owner {
    snapshot: Mutex<SurfaceSnapshot>,
    commands: Mutex<Vec<(CoreScope, CommandIntent)>>,
}

impl Owner {
    fn new(snapshot: SurfaceSnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
            commands: Mutex::new(Vec::new()),
        }
    }
}

impl SlintProductHost for Owner {
    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::SlintDesktop
    }

    fn read_snapshot(&self) -> Result<SurfaceSnapshot, Failure> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    fn execute(
        &self,
        rendered: Option<&SurfaceSnapshot>,
        action: SlintAction,
    ) -> Result<(), Failure> {
        let SlintAction::Command(intent) = action else {
            return execute_slint_age_action(self, rendered, action);
        };
        let scope = rendered
            .and_then(|snap| snap.core.scope())
            .expect("worker provided a routing scope");
        // Deliberately record every command, even when the scope is wrong:
        // the production dispatch, not this fake, must block stale writes.
        self.commands.lock().unwrap().push((scope, intent.clone()));
        let mut snapshot = self.snapshot.lock().unwrap();
        let row = &mut snapshot.pages.profiles.data.as_mut().unwrap().profiles[0];
        match intent {
            CommandIntent::RenameProfile { name, .. } => row.name = name,
            CommandIntent::UpdateSubscriptionSchedule { draft, .. } => {
                row.url = draft.url;
                row.auto_update_enabled = draft.auto_update_enabled;
                row.update_interval_hours = draft.update_interval_hours.parse().ok();
            }
            _ => panic!("unexpected owner command in the settings replay"),
        }
        Ok(())
    }
}

fn queue_save(surface: &SurfaceHarness) {
    pointer(surface.window(), WIDTH as f32 - 58., HEIGHT as f32 - 488.);
}

fn edit_replacement(surface: &SurfaceHarness, value: &str) {
    let app = surface.window();
    click(surface, 214., HEIGHT as f32 - 324.);
    key(app, Key::End);
    for _ in 0..app.get_profile_settings_url().chars().count() {
        key(app, Key::Backspace);
    }
    for c in value.chars() {
        key(app, c.to_string());
    }
    assert!(
        app.get_profile_settings_url() == value,
        "keyboard did not edit the replacement input"
    );
}

#[test]
fn the_settings_worker_checks_the_current_owner_before_the_queued_gesture_can_write() {
    let surface = start();
    open_settings(&surface);
    edit_name(&surface);
    queue_save(&surface);

    let owner = Owner::new(snapshot("worker-replacement-owner", URL_B));
    assert_eq!(surface.route_profile_settings(&owner).unwrap(), 1);
    assert!(
        owner.commands.lock().unwrap().is_empty(),
        "a gesture queued for A was routed to B"
    );
    assert!(surface.window().get_profile_settings_id().is_empty());
}

#[test]
fn explicit_replacement_uses_the_worker_readback_policy_without_issuing_a_refresh() {
    let surface = start();
    open_settings(&surface);
    edit_replacement(&surface, URL_B);
    queue_save(&surface);

    let mut live = snapshot("origin-owner", URL_A);
    let scope = live.core.scope().unwrap();
    live.pages.profiles.data.as_mut().unwrap().profiles[0].update_interval_hours = Some(36);
    let owner = Owner::new(live);
    assert_eq!(surface.route_profile_settings(&owner).unwrap(), 1);
    let written = owner.commands.lock().unwrap();
    let [(bound, CommandIntent::UpdateSubscriptionSchedule { profile_id, draft })] =
        written.as_slice()
    else {
        panic!("the sheet did not issue exactly one typed subscription setting");
    };
    assert_eq!(*bound, scope);
    assert_eq!(profile_id, ID);
    assert!(draft.url == URL_B && draft.auto_update_enabled);
    assert_eq!(draft.update_interval_hours, "36");
    assert!(surface.window().get_profile_settings_id().is_empty());
}

fn replacement_pixels(surface: &SurfaceHarness) -> Vec<[u8; 3]> {
    let frame = surface.window().window().take_snapshot().unwrap();
    let stride = frame.width() as usize;
    let pixels = frame.as_slice();
    let centre = HEIGHT as usize - 324;
    ((centre - 11)..(centre + 11))
        .flat_map(|y| &pixels[y * stride + 66..y * stride + 280])
        .map(|pixel| [pixel.r, pixel.g, pixel.b])
        .collect()
}

#[test]
fn the_replacement_paints_mask_glyphs_not_the_typed_characters() {
    let surface = start();
    open_settings(&surface);
    let blank = replacement_pixels(&surface);

    edit_replacement(&surface, "iiiiii");
    click(&surface, 230., HEIGHT as f32 - 376.);
    settle(&surface);
    let narrow = replacement_pixels(&surface);
    assert!(
        blank.iter().zip(&narrow).filter(|(a, b)| a != b).count() > 30,
        "the tested input crop never painted a filled value"
    );

    edit_replacement(&surface, "WWWWWW");
    click(&surface, 230., HEIGHT as f32 - 376.);
    settle(&surface);
    let wide = replacement_pixels(&surface);
    assert!(
        narrow == wide,
        "different letters remained visible instead of identical mask glyphs"
    );
}
