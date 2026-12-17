//! Slint navigation callbacks routed to the shared product owner.

use super::super::*;
use crate::navigation_route::page_for_target;
use crate::surface::workbenches::Workbenches;
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::NavigationTarget;
use infiltrator_contract::shell_sidebar_preference::SidebarExpansionIntent;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub(super) fn register(
    window: &AppWindow,
    requests: Sender<WorkerRequest>,
    latest: Arc<Mutex<Option<SurfaceSnapshot>>>,
    workbenches: Arc<Workbenches>,
) {
    let weak = window.as_weak();
    let sync_page = page_for_target(NavigationTarget::Shared(ShellPage::Sync));
    window.set_settings_sync_route(sync_page.unwrap_or_default().into());
    // Navigation and appearance previews belong to this shared component.
    let weak_for_navigation = weak.clone();
    let latest_for_navigation = Arc::clone(&latest);
    let workbenches_for_navigation = Arc::clone(&workbenches);
    window.on_navigate(move |page| {
        let (warning, sync_snapshot) = latest_for_navigation
            .lock()
            .ok()
            .and_then(|snapshot| {
                snapshot.as_ref().map(|snapshot| {
                    (
                        lumen_projection::snapshot_window_warning(snapshot, page.as_str()),
                        (sync_page == Some(page.as_str())).then(|| snapshot.clone()),
                    )
                })
            })
            .unwrap_or_default();
        // A route change is local. Paint the retained Sync model in this
        // frame rather than waiting for another host poll or running Sync.
        if let Some(snapshot) = sync_snapshot.as_ref()
            && let Some(window) = weak_for_navigation.upgrade()
            && window.get_page() == page
        {
            lumen_projection::project_workbench(&window, snapshot, &workbenches_for_navigation);
        }
        let _ = weak_for_navigation
            .clone()
            .upgrade_in_event_loop(move |window| {
                window.set_notice("".into());
                window.set_snapshot_window_warning(warning.into());
            });
    });
    let weak_for_search = weak.clone();
    let latest_for_search = Arc::clone(&latest);
    let workbenches_for_search = Arc::clone(&workbenches);
    window.on_title_bar_search_clicked(move || {
        if let Some(window) = weak_for_search.upgrade() {
            // The shell workbench page hosts the shared command palette, so
            // the title-bar search opens that page instead of guessing a
            // destination in the markup.
            window.set_page("ShellWorkbench".into());
            window.invoke_navigate("ShellWorkbench".into());
            // Render the local preview now, without starting a host command
            // or waiting for the next periodic owner observation.
            let snapshot = latest_for_search
                .lock()
                .ok()
                .and_then(|guard| guard.clone());
            if let Some(snapshot) = snapshot.as_ref() {
                lumen_projection::project_workbench(&window, snapshot, &workbenches_for_search);
            }
        }
    });
    let weak_for_scheme = weak.clone();
    window.on_color_scheme_changed(move |dark| {
        let _ = weak_for_scheme
            .clone()
            .upgrade_in_event_loop(move |window| window.set_application_dark_mode(dark));
    });
    let weak_for_sidebar = weak.clone();
    let tx_for_sidebar = requests.clone();
    window.on_toggle_sidebar_expansion(move || {
        queue_intent(
            &tx_for_sidebar,
            &weak_for_sidebar,
            CommandIntent::ApplySidebarExpansion {
                intent: SidebarExpansionIntent::Toggle,
            },
        );
    });
}
