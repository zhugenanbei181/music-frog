//! The Tools hub: the owner's capability-gated tool entries from the
//! navigation-capability snapshot. A press pushes that destination
//! onto the stack; which entries exist is the shared navigation
//! owner's answer, never a list kept here.

use super::workspace_status;
use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::{NavigationTarget, SURFACE_LOCAL_TRAFFIC};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use lurker_core_contract::page::PageStatus;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn tools() -> NavPage {
    let heading = store::tr("nav_tools");
    let rows = computed(|| store::read(rows_for));
    nav_page()
        .title(heading.clone())
        .header(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_b_color(move || theme().border)
                .child(
                    text(move || store::tr("nav_tools"))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().foreground),
                ),
        )
        .child(
            scroll().flex_1().child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_4()
                    .child(workspace_status::banner(
                        "tools-observation",
                        "nav_tools",
                        "workspace_tools_empty",
                        move || {
                            let status = store::read(|s| {
                                workspace_status::status(s.map(|s| &s.navigation_capability))
                            });
                            if status == PageStatus::Ready && rows.with(Vec::is_empty) {
                                PageStatus::Empty
                            } else {
                                status
                            }
                        },
                    ))
                    .child(each(
                        move || rows.get(),
                        |row: &ToolRow| row.route,
                        move |row, _| {
                            let entry = row.get_untracked();
                            let opener = element_ref();
                            button()
                                .element_ref(&opener)
                                .test_id(&format!("tools-link-{}", entry.label_key))
                                .on_press(move || {
                                    if rows.with(|published| published.contains(&entry)) {
                                        nav::push_from(entry.route, opener);
                                    }
                                })
                                .px_3()
                                .py_2()
                                .rounded(|| theme().radius)
                                .bg(|| theme().sidebar_accent)
                                .child(
                                    text(move || store::tr(entry.label_key))
                                        .text_color(|| theme().foreground),
                                )
                        },
                    )),
            ),
        )
}

/// One tool entry: its shared label key and the route it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ToolRow {
    label_key: &'static str,
    route: Route,
}

/// Resolve one entry target string through the shared navigation
/// owner. An unresolvable target opens nothing and is dropped here
/// rather than guessed at press time.
fn route_for_target(target: &str) -> Option<ToolRow> {
    if target == SURFACE_LOCAL_TRAFFIC {
        return Some(ToolRow {
            label_key: NavigationTarget::SurfaceLocal(SURFACE_LOCAL_TRAFFIC).label_key(),
            route: Route::Traffic,
        });
    }
    let page = ShellPage::ALL.iter().find(|page| page.id() == target)?;
    Some(ToolRow {
        label_key: NavigationTarget::Shared(*page).label_key(),
        route: Route::from_shell_page(*page),
    })
}

fn rows_for(snapshot: Option<&SurfaceSnapshot>) -> Vec<ToolRow> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let Some(capability) = workspace_status::ready(&snapshot.navigation_capability) else {
        return Vec::new();
    };
    capability
        .tool_entries
        .iter()
        .filter_map(|entry| route_for_target(&entry.target))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::navigation_capability::{
        NavigationCapabilitySnapshot, NavigationEntry, NavigationFeatureState,
    };
    use infiltrator_contract::surface::{HostKind, SurfaceKind};
    use lurker_core_contract::error::Failure;
    use lurker_core_contract::page::PageData;

    fn fixture_snapshot() -> SurfaceSnapshot {
        let mut snapshot = SurfaceSnapshot::unavailable(
            SurfaceKind::NshDesktop,
            HostKind::Desktop,
            Failure::unsupported("test host"),
        );
        snapshot.navigation_capability = PageData {
            status: PageStatus::Ready,
            data: Some(NavigationCapabilitySnapshot {
                surface: SurfaceKind::NshDesktop,
                features: NavigationFeatureState::default(),
                desktop_rows: Vec::new(),
                mobile_rows: Vec::new(),
                tool_entries: vec![
                    NavigationEntry::new("dns", &[]),
                    NavigationEntry::new("no-such-route", &[]),
                    NavigationEntry::new("traffic", &[]),
                ],
                active_destination: "overview".to_owned(),
            }),
        };
        snapshot
    }

    #[test]
    fn tool_entries_resolve_through_the_shared_owner() {
        let snapshot = fixture_snapshot();
        let rows = rows_for(Some(&snapshot));
        // The unresolvable target is dropped, never guessed.
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].route, Route::Dns);
        assert_eq!(rows[0].label_key, "nav_dns");
        assert_eq!(rows[1].route, Route::Traffic);
        assert!(rows_for(None).is_empty());
    }
}
