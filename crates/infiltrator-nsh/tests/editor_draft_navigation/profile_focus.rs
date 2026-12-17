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
use std::time::SystemTime;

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
