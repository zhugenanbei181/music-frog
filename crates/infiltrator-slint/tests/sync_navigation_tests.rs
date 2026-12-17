//! test-intent: behavior
//! Drive the product's mounted Settings and shell controls with an in-memory
//! owner. No Sync, backup, restore, or other real service is contacted.

use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::command_catalogue::{CommandCatalogue, CommandTarget, ShellPage};
use infiltrator_contract::language::LanguagePreference;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use infiltrator_contract::sync::SyncStatus;
use infiltrator_contract::sync_snapshot::{SnapshotItemSnapshot, SyncPageSnapshot};
use infiltrator_slint::surface::harness::{SurfaceHarness, SurfaceOutcome};
use infiltrator_slint::{AppWindow, LumenTheme, SlintAction};
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::{PageData, PageStatus};
use slint::platform::{Key, PointerEventButton, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalSize, Window};

#[test]
fn settings_sync_opens_the_owner_body_and_keyboard_back_restores_the_opener() {
    for width in [1180, 720] {
        let fixture = owner("https://sync-fixture.invalid", 1);
        let surface = mount(width, fixture);
        let app = surface.window();
        let window = app.window();
        click(window, settings_target(app));
        assert_eq!(app.get_page().as_str(), "Settings", "viewport {width}");
        settle(&surface);

        // The old Diagnostics and Sync affordance occupied this slot but
        // actually opened Doctor. Test the user-facing row, not open_page().
        click(window, sync_settings_row(app));
        settle(&surface);
        assert_eq!(
            app.get_page().as_str(),
            "Sync",
            "Settings' sync affordance did not mount Sync at viewport {width}",
        );
        assert_eq!(app.get_active_destination().as_str(), "settings");
        assert!(
            surface
                .workbench_item("sync-server")
                .unwrap()
                .detail
                .contains("sync-fixture.invalid"),
            "the first Sync frame must use the retained owner, before another poll"
        );
        assert!(
            surface
                .workbench_item("sync-snapshot/fixture-snapshot")
                .is_some()
        );
        no_commands(surface.navigate("Sync"));

        let before = visible_body(app);
        surface.publish_snapshot(owner("https://second-fixture.invalid", 2));
        settle(&surface);
        assert!(
            surface
                .workbench_item("sync-server")
                .unwrap()
                .detail
                .contains("second-fixture.invalid"),
        );
        assert!(
            before
                .iter()
                .zip(visible_body(app))
                .filter(|(a, b)| **a != *b)
                .count()
                > 20,
            "the owner's fact must paint in the visible Sync body, not just its model"
        );

        // The Back control takes focus on entry and survives the owner poll.
        // Its return remounts Settings and focuses this exact row, not a
        // separate owner action; another Return reopens Sync without a click.
        key(window, Key::Return);
        settle(&surface);
        assert_eq!(
            app.get_page().as_str(),
            "Settings",
            "keyboard Back at {width}"
        );
        no_commands(surface.navigate("Settings"));
        key(window, Key::Return);
        settle(&surface);
        assert_eq!(app.get_page().as_str(), "Sync", "returned focus at {width}");
        no_commands(surface.navigate("Sync"));
    }
}

#[test]
fn shell_sync_preview_is_a_read_only_fact_not_a_sync_action() {
    let surface = mount(1180, owner("https://sync-fixture.invalid", 1));
    let app = surface.window();
    assert!(CommandCatalogue::new().entries().iter().any(|entry| {
        entry.id == "nav.sync" && entry.target == CommandTarget::Navigate(ShellPage::Sync)
    }));
    no_commands(surface.title_bar_search());
    assert_eq!(app.get_page().as_str(), "ShellWorkbench");
    surface.publish_snapshot(owner("https://sync-fixture.invalid", 1));
    no_commands(surface.workbench_draft_edited("command-query", "Sync"));

    let details = surface
        .workbench_item("shell-command-palette/open")
        .unwrap();
    assert!(details.enabled);
    no_commands(surface.workbench_action(details.action_id.as_str(), ""));
    let go_to_sync = surface
        .workbench_items()
        .into_iter()
        .find(|item| {
            item.id.starts_with("shell-command-palette/fact/") && item.detail.contains("Go to Sync")
        })
        .expect("the shared catalogue projects the Sync entry into Details");
    assert_eq!(go_to_sync.kind.as_str(), "text");
    assert!(
        go_to_sync.action_id.is_empty(),
        "the preview text has no activation"
    );
    assert_eq!(app.get_page().as_str(), "ShellWorkbench");

    // Only record the locally emitted intent in the fake owner. The generic
    // panel confirmation is NOT an execution path for a catalogue fact.
    let confirm = surface
        .workbench_item("shell-command-palette/confirm")
        .unwrap();
    let SurfaceOutcome::Dispatched(actions) =
        surface.workbench_action(confirm.action_id.as_str(), "")
    else {
        panic!("the shell panel did not dispatch to the isolated owner");
    };
    assert!(matches!(
        actions.as_slice(),
        [SlintAction::Command(CommandIntent::UpdateSetting { key, value })]
            if key == "command_palette" && value.is_empty(),
    ));
    assert_eq!(app.get_page().as_str(), "ShellWorkbench");
}

fn mount(width: u32, snapshot: SurfaceSnapshot) -> SurfaceHarness {
    let surface = SurfaceHarness::new(None).unwrap();
    let app = surface.window();
    app.show().unwrap();
    app.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    app.window().set_size(PhysicalSize::new(width, 780));
    surface.publish_snapshot(snapshot);
    settle(&surface);
    surface
}

fn owner(server: &str, revision: u64) -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::SlintDesktop,
        HostKind::Desktop,
        Failure::unsupported("isolated Sync navigation fixture"),
    );
    snapshot.revision = revision;
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("slint-sync-test-core").unwrap(),
        None,
    ));
    snapshot.core.generation = 3;
    snapshot.language_settings.preference = Some(LanguagePreference::English);
    snapshot.pages.sync = PageData::ready(SyncPageSnapshot {
        status: SyncStatus::Configured,
        server_url: server.into(),
        username: "fixture-user".into(),
        last_sync: Some("2026-12-16T12:00:00Z".into()),
        auto_sync: false,
        conflict: None,
        snapshots: vec![SnapshotItemSnapshot {
            profile: "Fixture profile".into(),
            id: "fixture-snapshot".into(),
            timestamp: "2026-12-16T10:00:00Z".into(),
            device: "Fixture desktop".into(),
            size_bytes: Some(128),
        }],
        history_status: PageStatus::Ready,
    });
    snapshot
}

fn settings_target(app: &AppWindow) -> LogicalPosition {
    let theme = app.global::<LumenTheme>();
    let index = app
        .get_navigation_items()
        .iter()
        .position(|row| row.id == "settings")
        .unwrap();
    let start = if theme.get_sidebar_toggle_available() {
        app.get_receipt_chrome().sidebar_toggle
    } else {
        theme.get_rail_vertical_inset()
    };
    let row = theme.get_rail_row_height();
    LogicalPosition::new(
        theme.get_rail_width() / 2.,
        start + index as f32 * (row + theme.get_rail_item_gap()) + row / 2.,
    )
}

fn sync_settings_row(app: &AppWindow) -> LogicalPosition {
    let theme = app.global::<LumenTheme>();
    let body = app.get_capture_page_clip();
    // Aim for the middle of the fifth Settings row, below two section
    // headings and the two Resources rows. The heading text's measured
    // height may differ slightly by platform; the 56px row is much taller.
    let heading = theme.get_space_mobile_section_head_above()
        + 17.
        + theme.get_space_mobile_section_head_below();
    LogicalPosition::new(
        body.left + body.width / 2.,
        body.top
            + app.get_receipt_chrome().shell_top_air
            + 2. * heading
            + 3. * theme.get_space_1()
            + 6.5 * 56.,
    )
}

fn click(window: &Window, position: LogicalPosition) {
    let button = PointerEventButton::Left;
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
}

fn key(window: &Window, key: Key) {
    window.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    window.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

fn settle(surface: &SurfaceHarness) {
    update_timers_and_animations();
    surface.run_pending_events();
    surface.window().window().take_snapshot().unwrap();
}

fn no_commands(outcome: SurfaceOutcome) {
    assert!(
        matches!(outcome, SurfaceOutcome::Dispatched(ref owner_actions) if owner_actions.is_empty()),
        "a navigation or local preview must not write to the owner: {outcome:?}",
    );
}

fn visible_body(app: &AppWindow) -> Vec<u32> {
    let image = app.window().take_snapshot().unwrap();
    let body = app.get_capture_page_clip();
    let x0 = body.left as usize + 8;
    let x1 = (body.left + body.width).min(image.width() as f32) as usize;
    let y0 = body.top as usize + 8;
    let y1 = (body.top + body.height).min(image.height() as f32) as usize;
    assert!(x0 < x1 && y0 < y1);
    let stride = image.width() as usize;
    let pixels = image.as_slice();
    (y0..y1)
        .flat_map(|y| &pixels[y * stride + x0..y * stride + x1])
        .map(|pixel| u32::from_ne_bytes([pixel.r, pixel.g, pixel.b, pixel.a]))
        .collect()
}

#[test]
fn a_failed_slint_history_does_not_keep_an_actionable_cached_snapshot_row() {
    let surface = mount(1180, owner("https://sync-fixture.invalid", 1));
    let app = surface.window();
    let window = app.window();
    click(window, settings_target(app));
    settle(&surface);
    assert_eq!(app.get_page().as_str(), "Settings");
    click(window, sync_settings_row(app));
    settle(&surface);
    assert_eq!(app.get_page().as_str(), "Sync");

    let known_row = "sync-snapshot/fixture-snapshot";
    let enabled_history_row = || {
        surface
            .workbench_item(known_row)
            .is_some_and(|item| item.enabled && !item.action_id.is_empty())
    };
    assert!(
        enabled_history_row(),
        "the mounted app must show the Ready fixture before inducing failure"
    );
    let mut failed = owner("https://sync-fixture.invalid", 2);
    assert!(failed.core.scope().is_some());
    let history = failed.pages.sync.data.as_mut().unwrap();
    assert!(
        !history.snapshots.is_empty(),
        "the prior rows stay in the fixture"
    );
    history.history_status = PageStatus::Failed {
        failure: Failure::new(ErrorCode::Storage, "fixture local history refused", true),
    };
    surface.publish_snapshot(failed);
    settle(&surface);
    assert!(
        surface
            .workbench_item("sync-history")
            .is_some_and(|item| { item.detail.contains("fixture local history refused") }),
        "the mounted page must actually read the owner's failed history status"
    );
    assert!(
        !enabled_history_row(),
        "failed history still presents an enabled cached-row action"
    );
    assert!(
        surface
            .workbench_item("sync-now")
            .is_some_and(|item| item.enabled),
        "a history-only read failure must not disable a valid primary Sync page"
    );

    surface.publish_snapshot(owner("https://sync-fixture.invalid", 3));
    settle(&surface);
    assert!(
        enabled_history_row(),
        "a fresh applicable Ready observation restores the row"
    );

    let mut unobserved_page = owner("https://sync-fixture.invalid", 4);
    unobserved_page.pages.sync.status = PageStatus::Failed {
        failure: Failure::new(ErrorCode::Storage, "fixture Sync page refused", true),
    };
    surface.publish_snapshot(unobserved_page);
    settle(&surface);
    assert!(
        surface
            .workbench_item("sync-history")
            .is_some_and(|item| { item.detail.contains("fixture Sync page refused") }),
        "the retained history is not evidence that the main page is Ready"
    );
    assert!(!enabled_history_row());
    assert!(
        surface
            .workbench_item("sync-now")
            .is_some_and(|item| !item.enabled),
        "without a usable main observation the control cannot advertise Sync now"
    );
}
