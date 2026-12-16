//! Peer-product interaction identities and required state-machine paths.
//! UI toolkits and platform types never enter this registry.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FeatureSpec {
    pub id: &'static str,
    /// Native route to exercise. A nonempty selector is a capture target,
    /// not a claim of parity: that requires an exact scenario anchor and
    /// verified pixels for both viewports of the selected product build.
    pub nsh_page: &'static str,
    /// Slint's selector names the rendered workbench or page directly.
    /// Empty selectors have no independent rendered business carrier.
    pub slint_page: &'static str,
    pub required_paths: &'static [&'static str],
}

macro_rules! features {
    ($( $variant:ident => ($id:literal, $nsh:literal, $slint:literal, [$($path:literal),+]) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum FeatureId { $( $variant ),+ }
        impl FeatureId {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn spec(self) -> FeatureSpec {
                match self { $( Self::$variant => FeatureSpec {
                    id: $id, nsh_page: $nsh, slint_page: $slint,
                    required_paths: &[$($path),+],
                } ),+ }
            }
        }
    };
}

features! {
    LifecycleRecoveryPanel => ("lifecycle-recovery-panel", "doctor", "doctor", ["success", "error", "retry"]),
    CoreVersionRollbackConfirm => ("core-version-rollback-confirm", "runtime", "settings_workbench", ["success", "cancel", "error"]),
    SettingsPermissionPanel => ("settings-permission-panel", "settings", "settings_workbench", ["success", "error", "unsupported"]),
    SettingsPortConflictRepair => ("settings-port-conflict-repair", "settings", "settings_workbench", ["success", "error"]),
    SettingsTunPermission => ("settings-tun-permission", "settings", "settings_workbench", ["success", "cancel", "error", "unsupported"]),
    SettingsLanSecurity => ("settings-lan-security", "settings", "settings_workbench", ["success", "error"]),
    SettingsLanguageChoice => ("settings-language-choice", "settings", "settings_workbench", ["success", "error", "retry", "refresh", "focus"]),
    AppRoutingPolicyEditor => ("app-routing-policy-editor", "app_routing", "app_routing", ["success", "cancel", "error", "refresh", "unsupported"]),
    OverviewTopologyDrilldown => ("overview-topology-drilldown", "overview", "overview_workbench", ["success", "close"]),
    OverviewReconnectMask => ("overview-reconnect-mask", "overview", "overview_workbench", ["success", "error", "retry"]),
    OverviewCardReorder => ("overview-card-reorder", "overview", "overview", ["success", "cancel"]),
    ProxiesProbeSettings => ("proxies-probe-settings", "proxies", "proxies_workbench", ["success", "cancel", "error", "retry", "refresh"]),
    ProxiesSearchHighlight => ("proxies-search-highlight", "proxies", "proxies", ["success", "empty", "clear", "error", "retry", "refresh"]),
    ProxiesGroupExpanded => ("proxies-group-expanded", "proxies", "proxies_workbench", ["success", "close", "reorder", "added", "removed"]),
    ProxiesNodeDetailDrawer => ("proxies-node-detail-drawer", "proxies", "proxies_workbench", ["success", "close", "unsupported", "reorder", "removed", "error", "retry"]),
    ProxiesCustomNodeModal => ("proxies-custom-node-modal", "proxies", "proxies_workbench", ["success", "cancel", "error"]),
    ProxiesUriImportPreview => ("proxies-uri-import-preview", "proxies", "proxies_workbench", ["success", "cancel", "error"]),
    ProxiesGroupReorder => ("proxies-group-reorder", "proxies", "proxies_workbench", ["success", "cancel", "error", "retry", "refresh"]),
    SpeedtestProgressCancel => ("speedtest-progress-cancel", "runtime", "runtime_workbench", ["success", "cancel", "error"]),
    SpeedtestDetailsModal => ("speedtest-details-modal", "runtime", "runtime_workbench", ["success", "close", "unsupported"]),
    SpeedtestHistoryComparison => ("speedtest-history-comparison", "runtime", "runtime_workbench", ["success", "empty"]),
    ProfilesImportModal => ("profiles-import-modal", "profiles", "profiles", ["success", "cancel", "error"]),
    ProfilesDeleteConfirm => ("profiles-delete-confirm", "profiles", "profiles", ["success", "cancel", "error"]),
    ProfilesSubscriptionError => ("profiles-subscription-error", "profiles", "filters", ["error", "retry"]),
    ProfilesFilterEditor => ("profiles-filter-editor", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesAggregatorWizard => ("profiles-aggregator-wizard", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesAggregatorPreview => ("profiles-aggregator-preview", "profiles", "filters", ["success", "cancel", "error"]),
    ProfilesScriptSandbox => ("profiles-script-sandbox", "editor", "editor", ["unknown", "success", "error", "retry", "pending", "clear", "presets", "locale"]),
    ProfilesScriptExportReview => ("profiles-script-export-review", "editor", "editor", ["success", "cancel", "error", "retry", "pending", "unsupported", "locale"]),
    ProfilesDiffViewer => ("profiles-diff-viewer", "editor", "editor", ["success", "close"]),
    ProfilesSnapshotRestoreConfirm => ("profiles-snapshot-restore-confirm", "editor", "editor", ["success", "cancel", "error"]),
    EditorYamlErrorNavigation => ("editor-yaml-error-navigation", "editor", "editor", ["success", "error"]),
    EditorSnippetInsertion => ("editor-snippet-insertion", "editor", "editor", ["success", "error"]),
    EditorLargeDocumentWindow => ("editor-large-document-window", "editor", "editor", ["success"]),
    RulesSearchHighlight => ("rules-search-highlight", "rules", "rules", ["success", "empty"]),
    RulesListEditor => ("rules-list-editor", "rules", "rules_workbench", ["success", "cancel", "error", "retry", "refresh", "stale", "focus"]),
    RulesStatisticsInspector => ("rules-statistics-inspector", "rules", "rules_workbench", ["unknown", "success", "cancel", "error", "retry", "refresh", "stale", "pending", "locale", "cleanup"]),
    RulesTracerDrawer => ("rules-tracer-drawer", "rules", "rules_workbench", ["success", "close", "error"]),
    RulesOverrideEditor => ("rules-override-editor", "rules", "rules_workbench", ["success", "cancel", "error"]),
    RulesProviderRefreshError => ("rules-provider-refresh-error", "rules", "rules_workbench", ["success", "error", "retry"]),
    DnsLeakAlert => ("dns-leak-alert", "dns", "dns", ["success", "error", "unsupported"]),
    DnsQueryDetails => ("dns-query-details", "dns", "dns", ["success", "cancel", "error", "retry", "unsupported", "stale", "empty"]),
    DnsFakeIpFlushConfirm => ("dns-fake-ip-flush-confirm", "dns", "dns", ["success", "cancel", "error", "retry", "unsupported", "stale"]),
    DnsHostsEditor => ("dns-hosts-editor", "dns", "dns", ["success", "cancel", "error", "retry", "migration", "stale", "empty", "unsupported"]),
    ConnectionsDetailsDrawer => ("connections-details-drawer", "connections", "connections_workbench", ["success", "close", "unsupported", "reorder", "removed"]),
    ConnectionsCloseAllConfirm => ("connections-close-all-confirm", "connections", "connections_workbench", ["success", "cancel"]),
    ConnectionsSearchHighlight => ("connections-search-highlight", "connections", "connections", ["success", "empty"]),
    ConnectionsGrouping => ("connections-grouping", "connections", "connections_workbench", ["success"]),
    LogsScrollLock => ("logs-scroll-lock", "logs", "logs_workbench", ["success", "lock", "resume", "history", "growth"]),
    RuntimeTelemetryObservation => ("runtime-telemetry-observation", "runtime", "runtime_workbench", ["unknown", "zero", "error", "stale", "refresh", "locale"]),
    LogsRedactedExport => ("logs-redacted-export", "logs", "logs_workbench", ["success", "cancel", "error", "retry", "stale", "pending", "unsupported", "filtered"]),
    LogsSearchHighlight => ("logs-search-highlight", "logs", "logs", ["success", "empty", "error", "clear", "refresh", "locale", "stale"]),
    SyncConflictResolver => ("sync-conflict-resolver", "sync", "sync", ["success", "cancel", "error"]),
    SyncRestoreConfirm => ("sync-restore-confirm", "sync", "sync", ["success", "cancel", "error"]),
    DoctorFailureRecovery => ("doctor-failure-recovery", "doctor", "doctor", ["success", "error", "retry"]),
    // The repair-progress business: the doctor's own progress indicator is
    // the shared pending phase, so the required paths are the phase and the
    // owner's terminal answers.
    DoctorRepairProgress => ("doctor-repair-progress", "doctor", "doctor", ["pending", "success", "error", "retry"]),
    ShellCommandPalette => ("shell-command-palette", "overview", "shell_workbench", ["success", "cancel", "empty", "full-list", "locale", "refresh"]),
    ShellRoutingIntentControl => ("shell-routing-intent-control", "overview", "shell_workbench", ["success", "error", "retry", "close", "stale", "refresh", "pending", "unsupported", "guide"]),
    ShellRoutingIntentAuthentication => ("shell-routing-intent-authentication", "overview", "shell_workbench", ["error", "guide", "close"]),
    // Keyboard focus, IME composition and window-focus cadence are carried by
    // each product's window shell and toolkit. Neither surface has an independent page
    // or rendered business carrier for them, so both cells stay pending rather
    // than borrowing the overview page to claim a surface implementation.
    ShellKeyboardFocus => ("shell-keyboard-focus", "", "", ["success"]),
}

#[cfg(test)]
#[path = "parity_test.rs"]
mod parity_test;
