//! The NSH surface's route vocabulary.
//!
//! Routes are presentation vocabulary; which sidebar row is active is a
//! business fact owned by the shared navigation contract. This module only
//! maps the contract's destinations onto routes a user can open, never the
//! other way round.

use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::shell_navigation::{NavigationTarget, destination_for_route};

/// Every page this surface can mount. The `ShellPage` destinations are the
/// sidebar rows; the folded pages (DNS, Doctor, Sync, Tools, About,
/// Disclaimer, Licenses) and the Iced-local pages (Runtime, Editor) are
/// reachable through the Settings index and in-page links, exactly as on
/// the other surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Route {
    #[default]
    Overview,
    Proxies,
    Profiles,
    Rules,
    Connections,
    Logs,
    Traffic,
    Dns,
    Doctor,
    AppRouting,
    Sync,
    Settings,
    Tools,
    About,
    Disclaimer,
    Licenses,
    Editor,
    Runtime,
}

impl Route {
    /// Every route in stable enumeration order: the fifteen shared pages
    /// plus the two pages the Iced surface keeps local (Runtime, Editor).
    pub const ALL: [Self; 18] = [
        Self::Overview,
        Self::Proxies,
        Self::Profiles,
        Self::Rules,
        Self::Connections,
        Self::Logs,
        Self::Traffic,
        Self::Dns,
        Self::Doctor,
        Self::AppRouting,
        Self::Sync,
        Self::Settings,
        Self::Tools,
        Self::About,
        Self::Disclaimer,
        Self::Licenses,
        Self::Editor,
        Self::Runtime,
    ];

    /// The shared page behind this route, when it has one. Runtime and
    /// Editor are surface-local and deliberately have none: they are reached
    /// from the Overview runtime card and the Profiles editor action, as on
    /// Iced.
    pub const fn shell_page(self) -> Option<ShellPage> {
        match self {
            Self::Overview => Some(ShellPage::Overview),
            Self::Proxies => Some(ShellPage::Proxies),
            Self::Profiles => Some(ShellPage::Profiles),
            Self::Rules => Some(ShellPage::Rules),
            Self::Connections => Some(ShellPage::Connections),
            Self::Logs => Some(ShellPage::Logs),
            Self::Traffic => None,
            Self::Dns => Some(ShellPage::Dns),
            Self::Doctor => Some(ShellPage::Doctor),
            Self::AppRouting => Some(ShellPage::AppRouting),
            Self::Sync => Some(ShellPage::Sync),
            Self::Settings => Some(ShellPage::Settings),
            Self::Tools => Some(ShellPage::Tools),
            Self::About => Some(ShellPage::About),
            Self::Disclaimer => Some(ShellPage::Disclaimer),
            Self::Licenses => Some(ShellPage::Licenses),
            Self::Editor | Self::Runtime => None,
        }
    }

    /// Map a shared destination onto this surface's route.
    pub const fn from_shell_page(page: ShellPage) -> Self {
        match page {
            ShellPage::Overview => Self::Overview,
            ShellPage::Proxies => Self::Proxies,
            ShellPage::Profiles => Self::Profiles,
            ShellPage::Rules => Self::Rules,
            ShellPage::Connections => Self::Connections,
            ShellPage::Logs => Self::Logs,
            ShellPage::Dns => Self::Dns,
            ShellPage::Doctor => Self::Doctor,
            ShellPage::AppRouting => Self::AppRouting,
            ShellPage::Sync => Self::Sync,
            ShellPage::Settings => Self::Settings,
            ShellPage::Tools => Self::Tools,
            ShellPage::About => Self::About,
            ShellPage::Disclaimer => Self::Disclaimer,
            ShellPage::Licenses => Self::Licenses,
        }
    }

    /// The sidebar destination this route selects, resolved through the
    /// shared navigation owner. A route the registry does not know is a
    /// programming error, never a guessed row.
    pub fn navigation_target(self) -> NavigationTarget {
        destination_for_route(self.route_name())
            .unwrap_or_else(|| panic!("route {:?} has no navigation destination", self))
    }

    /// The actual page name for Back guidance, not its folded sidebar root.
    pub(crate) fn page_label_key(self) -> &'static str {
        match self {
            Self::Runtime => "settings_kernel_mgmt",
            Self::Editor => "tools_editor_title",
            _ => self
                .shell_page()
                .map(ShellPage::sidebar_key)
                .unwrap_or_else(|| self.navigation_target().label_key()),
        }
    }

    /// Whether this route consumes the live runtime observation snapshot.
    pub const fn observes_runtime(self) -> bool {
        matches!(
            self,
            Self::Overview | Self::Runtime | Self::Traffic | Self::Connections | Self::Logs
        )
    }

    const fn route_name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Proxies => "Proxies",
            Self::Profiles => "Profiles",
            Self::Rules => "Rules",
            Self::Connections => "Connections",
            Self::Logs => "Logs",
            Self::Traffic => "Traffic",
            Self::Dns => "Dns",
            Self::Doctor => "Doctor",
            Self::AppRouting => "AppRouting",
            Self::Sync => "Sync",
            Self::Settings => "Settings",
            Self::Tools => "Tools",
            Self::About => "About",
            Self::Disclaimer => "Disclaimer",
            Self::Licenses => "Licenses",
            Self::Editor => "Editor",
            Self::Runtime => "Runtime",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::shell_navigation::{
        NavigationTarget, SURFACE_LOCAL_TRAFFIC, desktop_items,
    };
    use infiltrator_contract::surface::SurfaceKind;

    #[test]
    fn every_route_resolves_through_the_shared_navigation_owner() {
        for route in Route::ALL {
            let target = route.navigation_target();
            assert!(
                desktop_items(SurfaceKind::NshDesktop)
                    .iter()
                    .any(|item| item.target == target),
                "route {route:?} resolves to {target:?}, which this surface does not mount"
            );
        }
    }

    #[test]
    fn shared_pages_round_trip_through_shell_page() {
        for page in ShellPage::ALL {
            assert_eq!(Route::from_shell_page(page).shell_page(), Some(page));
        }
        assert_eq!(Route::Traffic.shell_page(), None);
        assert_eq!(Route::Editor.shell_page(), None);
        assert_eq!(Route::Runtime.shell_page(), None);
    }

    #[test]
    fn traffic_is_the_only_surface_local_destination() {
        assert_eq!(
            Route::Traffic.navigation_target(),
            NavigationTarget::SurfaceLocal(SURFACE_LOCAL_TRAFFIC)
        );
        assert!(Route::Overview.observes_runtime());
        assert!(!Route::Profiles.observes_runtime());
    }
}
