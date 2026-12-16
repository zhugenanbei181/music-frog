//! The Tools hub: the owner's capability-gated tool entries from the
//! navigation-capability snapshot. A press pushes that destination
//! onto the stack; which entries exist is the shared navigation
//! owner's answer, never a list kept here.

use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::{NavigationTarget, SURFACE_LOCAL_TRAFFIC};
use infiltrator_contract::surface_snapshot::SurfaceSnapshot;
use nsh_base::{button, nav_page, theme};
use nsh_core::{element::NavPage, prelude::*};

use crate::nav;
use crate::route::Route;
use crate::store;

pub(crate) fn tools() -> NavPage {
    let heading = store::tr("nav_tools");
    let rows = computed(move || {
        let snapshot = store::snapshot();
        rows_for(snapshot.as_ref())
    });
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
            scroll()
                .flex_1()
                .child(view().flex_col().gap_2().p_4().child(each(
                    move || rows.get(),
                    |row: &ToolRow| row.key(),
                    |row, _depth| {
                        let ToolRow { label_key, route } = row.get_untracked();
                        button()
                            .on_press(move || nav::push(route))
                            .px_3()
                            .py_2()
                            .rounded(move || theme().radius)
                            .bg(move || theme().sidebar_accent)
                            .child(
                                text(store::tr(label_key)).text_color(move || theme().foreground),
                            )
                    },
                ))),
        )
}

/// One tool entry: its shared label key and the route it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ToolRow {
    label_key: &'static str,
    route: Route,
}

impl ToolRow {
    fn key(&self) -> String {
        format!("tool:{:?}", self.route)
    }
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
    let Some(capability) = snapshot.navigation_capability.data.as_ref() else {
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
    use lurker_core_contract::page::{PageData, PageStatus};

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
