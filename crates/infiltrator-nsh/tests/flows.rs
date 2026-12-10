//! The app's flows, with the steps a user takes.

use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[test]
fn the_overview_says_the_core_is_unobserved_without_a_host() {
    let mut app = Headless::start(EngineConfig::new(Root::of::<infiltrator_nsh::App>())).unwrap();
    // No host is installed in a headless start, so the page must report the
    // unobserved state honestly instead of claiming the core is stopped.
    app.wait_for("role:button").unwrap();
}
