//! Peer-product interaction identities and required state-machine paths.
//! UI toolkits and platform types never enter this registry.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FeatureSpec {
    pub id: &'static str,
    /// Page that carries the business on the Iced surface, and the route the
    /// Iced capture marker publishes after the interaction. An empty value
    /// means the Iced surface does not implement this business, so no Iced
    /// scenario anchor may claim it.
    pub iced_page: &'static str,
    pub bevy_page: &'static str,
    /// Page that carries the business on the Slint surface. An empty value means
    /// the third UI does not implement this business yet, so no Slint scenario
    /// anchor may claim it.
    pub slint_page: &'static str,
    pub required_paths: &'static [&'static str],
}

macro_rules! features {
    ($( $variant:ident => ($id:literal, $iced:literal, $bevy:literal, $slint:literal, [$($path:literal),+]) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum FeatureId { $( $variant ),+ }
        impl FeatureId {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn spec(self) -> FeatureSpec {
                match self { $( Self::$variant => FeatureSpec {
                    id: $id, iced_page: $iced, bevy_page: $bevy, slint_page: $slint,
                    required_paths: &[$($path),+],
                } ),+ }
            }
        }
    };
}

features! {
    LifecycleRecoveryPanel => ("lifecycle-recovery-panel", "doctor", "doctor", "doctor", ["success", "error", "retry"]),
    CoreVersionRollbackConfirm => ("core-version-rollback-confirm", "settings", "settings", "settings_workbench", ["success", "cancel", "error"]),
    SettingsPermissionPanel => ("settings-permission-panel", "settings", "settings", "settings_workbench", ["success", "error", "unsupported"]),
    SettingsPortConflictRepair => ("settings-port-conflict-repair", "settings", "settings", "settings_workbench", ["success", "error"]),
    SettingsTunPermission => ("settings-tun-permission", "settings", "settings", "settings_workbench", ["success", "cancel", "error", "unsupported"]),
    SettingsLanSecurity => ("settings-lan-security", "settings", "settings", "settings_workbench", ["success", "error"]),
    SettingsLanguageChoice => ("settings-language-choice", "settings", "settings", "settings_workbench", ["success", "error", "retry", "refresh", "focus"]),
    AppRoutingPolicyEditor => ("app-routing-policy-editor", "app_routing", "app_routing", "app_routing", ["success", "cancel", "error", "refresh", "unsupported"]),
    // The Iced drill-down lands on the Rules page (the shared navigation
    // target of the stage), so the capture marker publishes that route; the
    // Bevy drill-down is an in-place panel on Overview and keeps `overview`.
    OverviewTopologyDrilldown => ("overview-topology-drilldown", "rules", "overview", "overview_workbench", ["success", "close"]),
    OverviewReconnectMask => ("overview-reconnect-mask", "overview", "overview", "overview_workbench", ["success", "error", "retry"]),
    OverviewCardReorder => ("overview-card-reorder", "overview", "overview", "overview", ["success", "cancel"]),
    ProxiesProbeSettings => ("proxies-probe-settings", "proxies", "proxies", "proxies_workbench", ["success", "cancel", "error", "retry", "refresh"]),
    ProxiesSearchHighlight => ("proxies-search-highlight", "proxies", "proxies", "proxies", ["success", "empty", "clear", "error", "retry", "refresh"]),
    ProxiesGroupExpanded => ("proxies-group-expanded", "proxies", "proxies", "proxies_workbench", ["success", "close", "reorder", "added", "removed"]),
    ProxiesNodeDetailDrawer => ("proxies-node-detail-drawer", "proxies", "proxies", "proxies_workbench", ["success", "close", "unsupported", "reorder", "removed", "error", "retry"]),
    ProxiesCustomNodeModal => ("proxies-custom-node-modal", "proxies", "proxies", "proxies_workbench", ["success", "cancel", "error"]),
    ProxiesUriImportPreview => ("proxies-uri-import-preview", "proxies", "proxies", "proxies_workbench", ["success", "cancel", "error"]),
    ProxiesGroupReorder => ("proxies-group-reorder", "proxies", "proxies", "proxies_workbench", ["success", "cancel", "error", "retry", "refresh"]),
    SpeedtestProgressCancel => ("speedtest-progress-cancel", "overview", "overview", "runtime_workbench", ["success", "cancel", "error"]),
    SpeedtestDetailsModal => ("speedtest-details-modal", "runtime", "overview", "runtime_workbench", ["success", "close", "unsupported"]),
    SpeedtestHistoryComparison => ("speedtest-history-comparison", "runtime", "overview", "runtime_workbench", ["success", "empty"]),
    ProfilesImportModal => ("profiles-import-modal", "profiles", "profiles", "profiles", ["success", "cancel", "error"]),
    ProfilesDeleteConfirm => ("profiles-delete-confirm", "profiles", "profiles", "profiles", ["success", "cancel", "error"]),
    ProfilesSubscriptionError => ("profiles-subscription-error", "profiles", "profiles", "filters", ["error", "retry"]),
    ProfilesFilterEditor => ("profiles-filter-editor", "filter", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesAggregatorWizard => ("profiles-aggregator-wizard", "profiles", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesAggregatorPreview => ("profiles-aggregator-preview", "profiles", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesScriptSandbox => ("profiles-script-sandbox", "editor", "profiles", "editor", ["unknown", "success", "error", "retry", "pending", "clear", "presets", "locale"]),
    ProfilesScriptExportReview => ("profiles-script-export-review", "editor", "profiles", "editor", ["success", "cancel", "error", "retry", "pending", "unsupported", "locale"]),
    ProfilesDiffViewer => ("profiles-diff-viewer", "editor", "profiles", "editor", ["success", "close"]),
    ProfilesSnapshotRestoreConfirm => ("profiles-snapshot-restore-confirm", "editor", "profiles", "editor", ["success", "cancel", "error"]),
    EditorYamlErrorNavigation => ("editor-yaml-error-navigation", "editor", "profiles", "editor", ["success", "error"]),
    EditorSnippetInsertion => ("editor-snippet-insertion", "editor", "profiles", "editor", ["success", "error"]),
    EditorLargeDocumentWindow => ("editor-large-document-window", "editor", "profiles", "editor", ["success"]),
    RulesSearchHighlight => ("rules-search-highlight", "rules", "rules", "rules", ["success", "empty"]),
    RulesListEditor => ("rules-list-editor", "rules", "rules", "rules_workbench", ["success", "cancel", "error", "retry", "refresh", "stale", "focus"]),
    RulesStatisticsInspector => ("rules-statistics-inspector", "rules", "rules", "rules_workbench", ["unknown", "success", "cancel", "error", "retry", "refresh", "stale", "pending", "locale", "cleanup"]),
    RulesTracerDrawer => ("rules-tracer-drawer", "rules", "rules", "rules_workbench", ["success", "close", "error"]),
    RulesOverrideEditor => ("rules-override-editor", "rules", "rules", "rules_workbench", ["success", "cancel", "error"]),
    RulesProviderRefreshError => ("rules-provider-refresh-error", "rules-providers", "rules", "rules_workbench", ["success", "error", "retry"]),
    DnsLeakAlert => ("dns-leak-alert", "dns", "dns", "dns", ["success", "error", "unsupported"]),
    DnsQueryDetails => ("dns-query-details", "dns", "dns", "dns", ["success", "cancel", "error", "retry", "unsupported", "stale", "empty"]),
    DnsFakeIpFlushConfirm => ("dns-fake-ip-flush-confirm", "dns", "dns", "dns", ["success", "cancel", "error", "retry", "unsupported", "stale"]),
    DnsHostsEditor => ("dns-hosts-editor", "dns", "dns", "dns", ["success", "cancel", "error", "retry", "migration", "stale", "empty", "unsupported"]),
    ConnectionsDetailsDrawer => ("connections-details-drawer", "connections", "connections", "connections_workbench", ["success", "close", "unsupported", "reorder", "removed"]),
    ConnectionsCloseAllConfirm => ("connections-close-all-confirm", "connections", "connections", "connections_workbench", ["success", "cancel"]),
    ConnectionsSearchHighlight => ("connections-search-highlight", "connections", "connections", "connections", ["success", "empty"]),
    ConnectionsGrouping => ("connections-grouping", "connections", "connections", "connections_workbench", ["success"]),
    LogsScrollLock => ("logs-scroll-lock", "logs", "logs", "logs_workbench", ["success", "lock", "resume", "history", "growth"]),
    RuntimeTelemetryObservation => ("runtime-telemetry-observation", "runtime", "overview", "runtime_workbench", ["unknown", "zero", "error", "stale", "refresh", "locale"]),
    LogsRedactedExport => ("logs-redacted-export", "logs", "logs", "logs_workbench", ["success", "cancel", "error", "retry", "stale", "pending", "unsupported", "filtered"]),
    LogsSearchHighlight => ("logs-search-highlight", "logs", "logs", "logs", ["success", "empty", "error", "clear", "refresh", "locale", "stale"]),
    SyncConflictResolver => ("sync-conflict-resolver", "sync", "sync", "sync", ["success", "cancel", "error"]),
    // The Iced sync page renders no snapshot list and submits no restore
    // action; the surface carries the shared snapshot-restore workbench on
    // its editor page, the same owner view as the profiles restore review.
    SyncRestoreConfirm => ("sync-restore-confirm", "editor", "sync", "sync", ["success", "cancel", "error"]),
    DoctorFailureRecovery => ("doctor-failure-recovery", "doctor", "doctor", "doctor", ["success", "error", "retry"]),
    // The repair-progress business: the doctor's own progress indicator is
    // the shared pending phase, so the required paths are the phase and the
    // owner's terminal answers.
    DoctorRepairProgress => ("doctor-repair-progress", "doctor", "doctor", "doctor", ["pending", "success", "error", "retry"]),
    ShellCommandPalette => ("shell-command-palette", "overview", "overview", "shell_workbench", ["success", "cancel", "empty", "full-list", "locale", "refresh"]),
    ShellRoutingIntentControl => ("shell-routing-intent-control", "overview", "overview", "shell_workbench", ["success", "error", "retry", "close", "stale", "refresh", "pending", "unsupported", "guide"]),
    ShellRoutingIntentAuthentication => ("shell-routing-intent-authentication", "overview", "overview", "shell_workbench", ["error", "guide", "close"]),
    // Keyboard focus, IME composition and window-focus cadence are carried by
    // each product's window shell and toolkit. Slint has no independent page
    // or rendered business carrier for them, so its cell stays pending rather
    // than borrowing the overview page to claim a surface implementation.
    ShellKeyboardFocus => ("shell-keyboard-focus", "overview", "overview", "", ["success"]),
}

#[cfg(test)]
#[path = "parity_test.rs"]
mod parity_test;
