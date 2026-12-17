//! The Slint route behind each destination offered by the shared registry.
//! A destination ID identifies the active row; it is not a Slint page key.

use crate::AppWindow;
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::{
    NavigationTarget, SURFACE_LOCAL_TRAFFIC, destination_for_route,
};

pub(crate) fn page_for_target(target: NavigationTarget) -> Option<&'static str> {
    match target {
        NavigationTarget::Shared(ShellPage::Overview) => Some("Home"),
        NavigationTarget::Shared(ShellPage::Proxies) => Some("Proxy"),
        NavigationTarget::Shared(ShellPage::Profiles) => Some("Config"),
        NavigationTarget::Shared(ShellPage::Settings) => Some("Settings"),
        NavigationTarget::Shared(ShellPage::Connections) => Some("Connections"),
        NavigationTarget::Shared(ShellPage::Logs) => Some("Logs"),
        NavigationTarget::Shared(ShellPage::Rules) => Some("Rules"),
        NavigationTarget::Shared(ShellPage::Sync) => Some("Sync"),
        NavigationTarget::SurfaceLocal(SURFACE_LOCAL_TRAFFIC) => Some("Traffic"),
        _ => None,
    }
}

/// The shared contract owns the inverse: which row covers the current page,
/// including a Settings or Profiles subpage.
pub(crate) fn project_active(window: &AppWindow) {
    let page = window.get_page();
    let destination = destination_for_route(page.as_str()).map_or("", NavigationTarget::id);
    if window.get_active_destination().as_str() != destination {
        window.set_active_destination(destination.into());
    }
}

#[cfg(test)]
#[path = "navigation_route_tests.rs"]
mod tests;
