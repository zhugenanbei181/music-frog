//! Returning from a real YAML read must hand the keyboard back to its caller.

use super::{
    CATALOG, EDIT, ORIGINAL, PROFILE_NAV, PROFILE_ROW, WAIT, document, fixture, mounted_document,
};
use infiltrator_nsh::App;
use infiltrator_nsh::store::queue_host;
use nsh_core::Command;
use nsh_core::geometry::{Size, px};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;
use std::slice::from_ref;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

const WORKSPACE: &str = "id:shell-workspace";
const SEARCH: &str = "id:profiles-search";
const BIRCH: &str = "id:profile-activate-editor-focus-birch";
const QUERY: &str = "cedar";

#[test]
fn profiles_editor_back_restores_the_filtered_rows_edit_focus() {
    let owner = Arc::new(fixture());
    {
        let mut published = owner.source.lock().unwrap();
        let rows = &mut published.pages.profiles.data.as_mut().unwrap().profiles;
        rows[0].name = "Cedar local fixture".into();
        let mut birch = rows[0].clone();
        birch.id = "editor-focus-birch".into();
        birch.name = "Birch local fixture".into();
        birch.is_active = false;
        rows.push(birch);
    }
    let scope = owner.scope();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let mut app = Headless::start(config).unwrap();
    app.wait_for(WORKSPACE).unwrap();
    assert!(app.window_state("main").unwrap().unwrap().visible);
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    app.wait_for(CATALOG).unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
    app.wait_for(BIRCH).unwrap();

    // The search creates exactly one genuine row Edit target. The second
    // card makes a stale or lost query distinguishable from the initial view.
    app.wait_for(SEARCH).unwrap();
    app.type_text(SEARCH, QUERY).unwrap();
    app.wait_for_gone(BIRCH, WAIT).unwrap();
    assert_eq!(app.screen().input_field_text(SEARCH).unwrap(), Some(QUERY));
    assert!(app.screen().matches(PROFILE_ROW).unwrap());
    let opener = app.screen().press_target(EDIT).unwrap().unwrap();
    let workspace = app.screen().id(WORKSPACE).unwrap();
    assert_ne!(opener, workspace);
    app.press(EDIT).unwrap();
    let (yaml, loaded) = mounted_document(&mut app);
    assert_eq!(loaded, ORIGINAL);
    owner.assert_loads(from_ref(&scope));
    app.wait_for_gone(SEARCH, WAIT).unwrap();

    let first_return_command = app.screen().commands().len();
    app.press_key("Alt+Left").unwrap();
    app.wait_for_gone(&yaml, WAIT).unwrap();
    app.wait_for(CATALOG).unwrap();
    app.wait_for(SEARCH).unwrap();
    assert_eq!(
        app.screen().input_field_text(SEARCH).unwrap(),
        Some(QUERY),
        "Back did not retain the visible Profiles search"
    );
    assert!(!app.screen().matches(BIRCH).unwrap());
    assert!(app.screen().matches(PROFILE_ROW).unwrap());
    assert_eq!(
        app.screen().press_target(EDIT).unwrap(),
        Some(opener),
        "Back must reveal the same mounted Cedar Edit button"
    );
    owner.assert_loads(from_ref(&scope));

    // Record native focus commands without moving the pointer or tabbing.
    // The next key proves whether the focus transfer actually took effect.
    let focus_targets: Vec<_> = app.screen().commands()[first_return_command..]
        .iter()
        .filter_map(|(node, command)| matches!(command, Command::Focus).then_some(*node))
        .collect();
    app.press_key("Enter").unwrap();
    let reopened = app.wait_until(
        "Enter alone reopened Cedar's verified YAML",
        WAIT,
        |screen| document(screen).is_some_and(|(_, contents)| contents == ORIGINAL),
    );
    assert!(
        reopened.is_ok(),
        "Back returned with the Cedar search intact, but Enter did not reopen Cedar. \
         Edit opener: {opener:?}; workspace: {workspace:?}; focus requests: {focus_targets:?}; \
         owner ledger: {:?}; observation: {reopened:?}",
        *owner.ledger.lock().unwrap()
    );
    owner.assert_loads(&[scope.clone(), scope]);
    assert!(
        focus_targets.contains(&opener),
        "the return did not request focus on Cedar's original Edit button: {focus_targets:?}"
    );
}

#[derive(Clone, Copy)]
enum OriginChange {
    NewCore,
    RemovedRow,
}

#[test]
fn profiles_editor_back_does_not_lend_focus_to_a_same_id_replacement_core() {
    changed_origin(OriginChange::NewCore);
}

#[test]
fn profiles_editor_back_with_a_removed_row_falls_back_without_loading_anything() {
    changed_origin(OriginChange::RemovedRow);
}

fn changed_origin(change: OriginChange) {
    let owner = Arc::new(fixture());
    let first = owner.scope();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    config.clock = Clock::manual(SystemTime::UNIX_EPOCH);
    let mut app = Headless::start(config).unwrap();
    app.wait_for(WORKSPACE).unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(900.0),
    })
    .unwrap();
    app.wait_for(PROFILE_NAV).unwrap();
    app.press(PROFILE_NAV).unwrap();
    app.wait_for(SEARCH).unwrap();
    // "fixture" is in both owners' labels. The search must not hide the
    // replacement and accidentally turn the same-id case into a removal.
    app.type_text(SEARCH, "fixture").unwrap();
    app.wait_for(PROFILE_ROW).unwrap();
    let old_opener = app.screen().press_target(EDIT).unwrap().unwrap();
    app.press(EDIT).unwrap();
    let (yaml, _) = mounted_document(&mut app);
    owner.assert_loads(from_ref(&first));
    let expected = match change {
        OriginChange::NewCore => (owner.advance_core_owner(), vec![super::PROFILE.to_owned()]),
        OriginChange::RemovedRow => {
            let mut published = owner.source.lock().unwrap();
            published
                .pages
                .profiles
                .data
                .as_mut()
                .unwrap()
                .profiles
                .clear();
            published.revision += 1;
            (first.clone(), Vec::new())
        }
    };
    app.wait_until(
        "the fake has published the changed catalog while Editor is still mounted",
        WAIT,
        |s| {
            owner.last_catalog.lock().unwrap().as_ref() == Some(&expected)
                && s.matches(&yaml).unwrap()
        },
    )
    .unwrap();
    let since = app.screen().commands().len();
    app.press_key("Alt+Left").unwrap();
    app.wait_for(CATALOG).unwrap();
    app.wait_for_gone(&yaml, WAIT).unwrap();
    match change {
        OriginChange::NewCore => {
            app.wait_until(
                "the replacement row is in the filtered catalog",
                WAIT,
                |screen| {
                    screen
                        .accessibility(Some(PROFILE_ROW))
                        .unwrap()
                        .is_some_and(|r| r.name.contains(super::REPLACEMENT))
                },
            )
            .unwrap();
            assert_eq!(
                app.screen().input_field_text(SEARCH).unwrap(),
                Some("fixture")
            );
        }
        OriginChange::RemovedRow => {
            app.wait_for_gone(PROFILE_ROW, WAIT).unwrap();
        }
    }
    let focused: Vec<_> = app.screen().commands()[since..]
        .iter()
        .filter_map(|(id, command)| matches!(command, Command::Focus).then_some(*id))
        .collect();
    app.press_key("Enter").unwrap();
    app.wait(Duration::from_millis(650)).unwrap();
    owner.assert_loads(from_ref(&first));
    assert!(
        app.screen().matches(CATALOG).unwrap(),
        "Enter alone left the catalog"
    );
    assert!(
        !focused.contains(&old_opener),
        "Back focused a retired opener: {focused:?}"
    );
    assert!(!focused.is_empty(), "Back left no requested focus target");
    if matches!(change, OriginChange::NewCore) {
        // This owner remains accessible by an intentional new gesture.
        app.press(EDIT).unwrap();
        let _ = mounted_document(&mut app);
        owner.assert_loads(&[first, expected.0]);
    }
}
