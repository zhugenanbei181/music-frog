use super::*;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::AppRoutingPageSnapshot;
use lurker_core_contract::error::Failure;
use lurker_core_contract::page::PageData;

fn fixture_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::NshDesktop,
        HostKind::Desktop,
        Failure::unsupported("test host"),
    );
    snapshot.pages.app_routing = PageData {
        status: PageStatus::Ready,
        data: Some(AppRoutingPageSnapshot {
            mode: AppRoutingMode::ProxySelected,
            include_system: false,
            apps: vec![
                AppSnapshot {
                    id: "app-chrome".to_owned(),
                    name: "Chrome".to_owned(),
                    process_name: "chrome.exe".to_owned(),
                    rule: AppRoutingRule::Proxy,
                    is_system: false,
                },
                AppSnapshot {
                    id: "app-term".to_owned(),
                    name: "Terminal".to_owned(),
                    process_name: "Terminal".to_owned(),
                    rule: AppRoutingRule::Direct,
                    is_system: false,
                },
            ],
            uwp_loopback: Default::default(),
        }),
    };
    snapshot
}

#[test]
fn rows_carry_ids_names_processes_and_rules() {
    let snapshot = fixture_snapshot();
    let rows = rows_for(Some(&snapshot), "", SystemRows::HostDefault);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].app_id, "app-chrome");
    assert_eq!(rows[0].name, "Chrome");
    assert_eq!(rows[0].process.as_deref(), Some("chrome.exe"));
    assert_eq!(rows[0].rule, AppRoutingRule::Proxy);
    // Process repeats the display name: no second fact to show.
    assert_eq!(rows[1].name, "Terminal");
    assert_eq!(rows[1].process, None);
    assert_eq!(rows[1].rule, AppRoutingRule::Direct);
    let line = summary_line("zh-CN", Some(&snapshot));
    assert!(line.contains('2'), "{line}");
}

#[test]
fn intents_carry_mode_and_snapshot_app_id() {
    assert_eq!(
        mode_intent(AppRoutingMode::BypassSelected),
        CommandIntent::SetAppRoutingMode {
            mode: AppRoutingMode::BypassSelected
        }
    );
    assert_eq!(
        set_rule_intent("app-chrome", AppRoutingRule::Block),
        CommandIntent::SetAppRule {
            app_id: "app-chrome".to_owned(),
            rule: AppRoutingRule::Block
        }
    );
}

#[test]
fn selection_and_filter_use_owner_ids_without_guessing_membership_from_rules() {
    let mut snapshot = fixture_snapshot();
    snapshot.pages.app_routing.data.as_mut().unwrap().apps[0].is_system = true;
    assert!(rows_for(Some(&snapshot), "Chrome", SystemRows::HostDefault).is_empty());
    assert_eq!(
        rows_for(Some(&snapshot), "EXE", SystemRows::Show)[0].app_id,
        "app-chrome"
    );
    assert_eq!(
        rows_for(Some(&snapshot), "app-term", SystemRows::Hide).len(),
        1
    );
    let selection = AppRoutingPackageSelection::Selected;
    assert_eq!(
        package_intent(Some(&snapshot), " com.example ", selection),
        Some(CommandIntent::SetAppRoutingPackageSelection {
            app_id: "com.example".into(),
            selection
        })
    );
    assert!(package_intent(Some(&snapshot), "  ", selection).is_none());
    snapshot.pages.app_routing.data.as_mut().unwrap().mode = AppRoutingMode::ProxyAll;
    assert!(package_intent(Some(&snapshot), "com.example", selection).is_none());
}

#[test]
fn exemptions_require_the_exact_observed_package_and_host_support() {
    use infiltrator_contract::uwp::UwpLoopbackSnapshot;
    let mut snapshot = fixture_snapshot();
    let package = UwpPackageSnapshot {
        sid: "SID-1".into(),
        display_name: "Example".into(),
        package_family_name: "org.example".into(),
        loopback_exempt: false,
    };
    assert_eq!(exemption(Some(&snapshot), &package), None);
    snapshot
        .pages
        .app_routing
        .data
        .as_mut()
        .unwrap()
        .uwp_loopback = UwpLoopbackSnapshot::supported(7, vec![package.clone()]);
    assert_eq!(packages(Some(&snapshot), "ORG."), vec![package.clone()]);
    assert_eq!(
        exemption(Some(&snapshot), &package),
        Some(CommandIntent::SetUwpAppExemption {
            sid: "SID-1".into(),
            exempt: true
        })
    );
    let stale = UwpPackageSnapshot {
        loopback_exempt: true,
        ..package
    };
    assert_eq!(exemption(Some(&snapshot), &stale), None);
}

#[test]
fn without_a_snapshot_the_page_is_honestly_empty() {
    assert!(rows_for(None, "", SystemRows::HostDefault).is_empty());
    let line = summary_line("zh-CN", None);
    assert!(!line.is_empty());
}
