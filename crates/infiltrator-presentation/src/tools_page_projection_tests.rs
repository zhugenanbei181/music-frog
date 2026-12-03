use super::*;
use infiltrator_contract::navigation_capability::NavigationCapabilitySnapshot;
use infiltrator_contract::surface::SurfaceKind;

fn model_from_owner() -> ToolsPageModel {
    let snapshot = NavigationCapabilitySnapshot::resolve(
        SurfaceKind::BevyDesktop,
        Default::default(),
        "overview",
    );
    tools_page_model(&snapshot.tool_entries)
}

#[test]
fn tools_sections_are_typed_and_ordered() {
    let model = model_from_owner();
    assert_eq!(
        model
            .sections()
            .iter()
            .map(|section| section.kind)
            .collect::<Vec<_>>(),
        ToolsSectionKind::ALL.to_vec()
    );
}

#[test]
fn navigation_is_projected_from_the_owner_only() {
    let model = model_from_owner();
    let navigation = &model.sections()[0];
    assert!(navigation.rows.iter().any(|row| matches!(
        row,
        ToolsPageRow::Navigation(ToolsNavigationRow {
            target: ToolsPageTarget::Doctor,
            ..
        })
    )));
    assert!(
        !navigation
            .rows
            .iter()
            .any(|row| matches!(row, ToolsPageRow::Settings(_)))
    );
}

#[test]
fn settings_rows_map_to_existing_routes_or_typed_reasons() {
    let model = model_from_owner();
    let settings = &model.sections()[1];
    assert_eq!(
        settings.rows,
        vec![
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Locale,
                availability: ToolsPageAvailability::Available(ToolsPageTarget::Settings),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Theme,
                availability: ToolsPageAvailability::Available(ToolsPageTarget::Settings),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Hotkey,
                availability: ToolsPageAvailability::Unavailable(
                    "tools_settings_hotkey_unavailable"
                ),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Access,
                availability: ToolsPageAvailability::Unavailable(
                    "tools_settings_access_unavailable"
                ),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Backup,
                availability: ToolsPageAvailability::Unavailable(
                    "tools_settings_backup_unavailable"
                ),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::Advanced,
                availability: ToolsPageAvailability::Unavailable(
                    "tools_settings_advanced_unavailable"
                ),
            }),
            ToolsPageRow::Settings(ToolsSettingsRow {
                control: ToolsSettingsControl::General,
                availability: ToolsPageAvailability::Available(ToolsPageTarget::Settings),
            }),
        ]
    );
}

#[test]
fn other_sections_are_fixed_and_exhaustive() {
    let model = model_from_owner();
    let other = &model.sections()[2];
    assert_eq!(
        other
            .rows
            .iter()
            .filter_map(|row| match row {
                ToolsPageRow::Other(row) => Some(row.target),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![
            ToolsPageTarget::Disclaimer,
            ToolsPageTarget::Licenses,
            ToolsPageTarget::About,
        ]
    );
}

#[test]
fn fixed_other_rows_do_not_duplicate_into_navigation() {
    let model = model_from_owner();
    let other_targets = model.sections()[2]
        .rows
        .iter()
        .filter_map(|row| match row {
            ToolsPageRow::Other(row) => Some(row.target),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        model.sections()[0]
            .rows
            .iter()
            .filter_map(|row| match row {
                ToolsPageRow::Navigation(row) => Some(row.target),
                _ => None,
            })
            .all(|target| !other_targets.contains(&target)),
        "About, Disclaimer and Licenses belong to Other only"
    );
}
