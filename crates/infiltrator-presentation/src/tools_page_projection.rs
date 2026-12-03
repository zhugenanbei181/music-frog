//! The one owner of the Tools page's typed three-section model.

use infiltrator_contract::command_catalogue::ShellPage;
use infiltrator_contract::navigation_capability::NavigationEntry;

/// The page-level sections, in the order the Tools page reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolsSectionKind {
    #[default]
    Navigation,
    Settings,
    Other,
}

impl ToolsSectionKind {
    pub const ALL: [ToolsSectionKind; 3] = [
        ToolsSectionKind::Navigation,
        ToolsSectionKind::Settings,
        ToolsSectionKind::Other,
    ];

    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Navigation => "nav_tools",
            Self::Settings => "nav_settings",
            Self::Other => "tools_other_title",
        }
    }
}

/// The canonical Tools destinations this crate can publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolsPageTarget {
    Connections,
    Logs,
    Dns,
    Doctor,
    AppRouting,
    Sync,
    Settings,
    About,
    Disclaimer,
    Licenses,
}

/// The seven upstream settings rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolsSettingsControl {
    Locale,
    Theme,
    Hotkey,
    Access,
    Backup,
    Advanced,
    General,
}

impl ToolsSettingsControl {
    pub const ALL: [ToolsSettingsControl; 7] = [
        ToolsSettingsControl::Locale,
        ToolsSettingsControl::Theme,
        ToolsSettingsControl::Hotkey,
        ToolsSettingsControl::Access,
        ToolsSettingsControl::Backup,
        ToolsSettingsControl::Advanced,
        ToolsSettingsControl::General,
    ];

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Locale => "tools_settings_locale",
            Self::Theme => "tools_settings_theme",
            Self::Hotkey => "tools_settings_hotkey",
            Self::Access => "tools_settings_access",
            Self::Backup => "tools_settings_backup",
            Self::Advanced => "tools_settings_advanced",
            Self::General => "tools_settings_general",
        }
    }
}

/// The typed availability of one Tools row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolsPageAvailability {
    Available(ToolsPageTarget),
    Unavailable(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsNavigationRow {
    pub target: ToolsPageTarget,
    pub label_key: &'static str,
    pub description_key: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsSettingsRow {
    pub control: ToolsSettingsControl,
    pub availability: ToolsPageAvailability,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsOtherRow {
    pub target: ToolsPageTarget,
    pub label_key: &'static str,
    pub description_key: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolsPageRow {
    Navigation(ToolsNavigationRow),
    Settings(ToolsSettingsRow),
    Other(ToolsOtherRow),
}

impl ToolsPageRow {
    pub const fn label_key(&self) -> &'static str {
        match self {
            Self::Navigation(row) => row.label_key,
            Self::Other(row) => row.label_key,
            Self::Settings(row) => row.control.label_key(),
        }
    }

    pub const fn description_key(&self) -> Option<&'static str> {
        match self {
            Self::Navigation(row) => row.description_key,
            Self::Other(row) => row.description_key,
            Self::Settings(_) => None,
        }
    }

    pub const fn availability(&self) -> Option<ToolsPageAvailability> {
        match self {
            Self::Navigation(row) => Some(ToolsPageAvailability::Available(row.target)),
            Self::Other(row) => Some(ToolsPageAvailability::Available(row.target)),
            Self::Settings(row) => Some(row.availability),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsSection {
    pub kind: ToolsSectionKind,
    pub rows: Vec<ToolsPageRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolsPageModel {
    sections: Vec<ToolsSection>,
}

impl ToolsPageModel {
    pub fn sections(&self) -> &[ToolsSection] {
        &self.sections
    }
}

/// Fold the owner-published dynamic entries and the page's fixed vocabulary
/// into the three canonical Tools sections.
pub fn tools_page_model(entries: &[NavigationEntry]) -> ToolsPageModel {
    let navigation = entries
        .iter()
        .filter_map(target_for_navigation_entry)
        .map(|target| {
            ToolsPageRow::Navigation(ToolsNavigationRow {
                target,
                label_key: target.label_key(),
                description_key: target.tools_description_key(),
            })
        })
        .collect::<Vec<_>>();
    let settings = ToolsSettingsControl::ALL
        .map(|control| {
            let availability = match control {
                ToolsSettingsControl::Locale
                | ToolsSettingsControl::Theme
                | ToolsSettingsControl::General => {
                    ToolsPageAvailability::Available(ToolsPageTarget::Settings)
                }
                ToolsSettingsControl::Hotkey => {
                    ToolsPageAvailability::Unavailable("tools_settings_hotkey_unavailable")
                }
                ToolsSettingsControl::Access => {
                    ToolsPageAvailability::Unavailable("tools_settings_access_unavailable")
                }
                ToolsSettingsControl::Backup => {
                    ToolsPageAvailability::Unavailable("tools_settings_backup_unavailable")
                }
                ToolsSettingsControl::Advanced => {
                    ToolsPageAvailability::Unavailable("tools_settings_advanced_unavailable")
                }
            };
            ToolsPageRow::Settings(ToolsSettingsRow {
                control,
                availability,
            })
        })
        .to_vec();
    let other = [
        (ToolsPageTarget::Disclaimer, Some("tools_disclaimer_desc")),
        (ToolsPageTarget::Licenses, Some("tools_licenses_desc")),
        (ToolsPageTarget::About, Some("tools_about_desc")),
    ]
    .into_iter()
    .map(|(target, description_key)| {
        ToolsPageRow::Other(ToolsOtherRow {
            target,
            label_key: target.label_key(),
            description_key,
        })
    })
    .collect();

    ToolsPageModel {
        sections: vec![
            ToolsSection {
                kind: ToolsSectionKind::Navigation,
                rows: navigation,
            },
            ToolsSection {
                kind: ToolsSectionKind::Settings,
                rows: settings,
            },
            ToolsSection {
                kind: ToolsSectionKind::Other,
                rows: other,
            },
        ],
    }
}

fn target_for_navigation_entry(entry: &NavigationEntry) -> Option<ToolsPageTarget> {
    ShellPage::ALL
        .iter()
        .copied()
        .find(|page| page.id() == entry.target)
        .and_then(|page| match page {
            ShellPage::About | ShellPage::Disclaimer | ShellPage::Licenses => None,
            other => target_for_shell_page(other),
        })
}

const fn target_for_shell_page(page: ShellPage) -> Option<ToolsPageTarget> {
    match page {
        ShellPage::Connections => Some(ToolsPageTarget::Connections),
        ShellPage::Logs => Some(ToolsPageTarget::Logs),
        ShellPage::Dns => Some(ToolsPageTarget::Dns),
        ShellPage::Doctor => Some(ToolsPageTarget::Doctor),
        ShellPage::AppRouting => Some(ToolsPageTarget::AppRouting),
        ShellPage::Sync => Some(ToolsPageTarget::Sync),
        ShellPage::Settings => Some(ToolsPageTarget::Settings),
        ShellPage::About => Some(ToolsPageTarget::About),
        ShellPage::Disclaimer => Some(ToolsPageTarget::Disclaimer),
        ShellPage::Licenses => Some(ToolsPageTarget::Licenses),
        _ => None,
    }
}

impl ToolsPageTarget {
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Connections => "nav_connections",
            Self::Logs => "nav_logs",
            Self::Dns => "nav_dns",
            Self::Doctor => "nav_doctor",
            Self::AppRouting => "nav_app_routing",
            Self::Sync => "nav_sync",
            Self::Settings => "nav_settings",
            Self::About => "nav_about",
            Self::Disclaimer => "nav_disclaimer",
            Self::Licenses => "nav_licenses",
        }
    }

    pub const fn tools_description_key(self) -> Option<&'static str> {
        match self {
            Self::Connections => Some("tools_connections_desc"),
            Self::Logs => Some("tools_logs_desc"),
            Self::Dns => Some("tools_dns_desc"),
            Self::Doctor => Some("tools_doctor_desc"),
            Self::AppRouting => Some("tools_app_routing_desc"),
            Self::Sync => Some("tools_sync_desc"),
            Self::Settings => Some("tools_settings_desc"),
            Self::About => Some("tools_about_desc"),
            Self::Disclaimer => Some("tools_disclaimer_desc"),
            Self::Licenses => Some("tools_licenses_desc"),
        }
    }
}

#[cfg(test)]
#[path = "tools_page_projection_tests.rs"]
mod tests;
