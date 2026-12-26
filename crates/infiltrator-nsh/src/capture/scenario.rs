//! Typed capture scenarios for the NSH native receipt backend.
//!
//! A scenario is one parity business the surface carries. The capture drives
//! the real product widgets through their GTK actions and text editors, then
//! publishes the rendered bounds of the business outcome only after a frame
//! actually changed. A name the surface does not carry has no plan and can
//! never be published as activated.

/// One real widget gesture the capture performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Type into the page's own native text editor.
    Type {
        target: &'static str,
        value: &'static str,
    },
    /// Press the page's own control through its accessibility action.
    Press { target: &'static str },
}

/// What proves the business outcome really reached the surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The frame inside `anchor` changed after the gesture.
    Changed { anchor: &'static str },
    /// The widget `anchor` appeared and is mapped.
    Visible { anchor: &'static str },
}

/// The complete activation of one business.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenarioPlan {
    pub steps: &'static [Step],
    pub outcome: Outcome,
}

/// Every parity business the NSH capture backend knows by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureScenario {
    LifecycleRecoveryPanel,
    CoreVersionRollbackConfirm,
    SettingsPermissionPanel,
    SettingsPortConflictRepair,
    SettingsTunPermission,
    SettingsLanSecurity,
    SettingsLanguageChoice,
    AppRoutingPolicyEditor,
    OverviewTopologyDrilldown,
    OverviewReconnectMask,
    OverviewCardReorder,
    ProxiesProbeSettings,
    ProxiesSearchHighlight,
    ProxiesGroupExpanded,
    ProxiesNodeDetailDrawer,
    ProxiesCustomNodeModal,
    ProxiesUriImportPreview,
    ProxiesGroupReorder,
    SpeedtestProgressCancel,
    SpeedtestDetailsModal,
    SpeedtestHistoryComparison,
    ProfilesImportModal,
    ProfilesDeleteConfirm,
    ProfilesSubscriptionError,
    ProfilesFilterEditor,
    ProfilesAggregatorWizard,
    ProfilesAggregatorPreview,
    ProfilesScriptSandbox,
    ProfilesScriptExportReview,
    ProfilesDiffViewer,
    ProfilesSnapshotRestoreConfirm,
    EditorYamlErrorNavigation,
    EditorSnippetInsertion,
    EditorLargeDocumentWindow,
    RulesSearchHighlight,
    RulesListEditor,
    RulesStatisticsInspector,
    RulesTracerDrawer,
    RulesOverrideEditor,
    RulesProviderRefreshError,
    DnsLeakAlert,
    DnsQueryDetails,
    DnsFakeIpFlushConfirm,
    DnsHostsEditor,
    ConnectionsDetailsDrawer,
    ConnectionsCloseAllConfirm,
    ConnectionsSearchHighlight,
    ConnectionsGrouping,
    LogsScrollLock,
    RuntimeTelemetryObservation,
    LogsRedactedExport,
    LogsSearchHighlight,
    SyncConflictResolver,
    SyncRestoreConfirm,
    DoctorFailureRecovery,
    DoctorRepairProgress,
    ShellCommandPalette,
    ShellRoutingIntentControl,
    ShellRoutingIntentAuthentication,
}

pub(crate) const ALL: [CaptureScenario; 59] = [
    CaptureScenario::LifecycleRecoveryPanel,
    CaptureScenario::CoreVersionRollbackConfirm,
    CaptureScenario::SettingsPermissionPanel,
    CaptureScenario::SettingsPortConflictRepair,
    CaptureScenario::SettingsTunPermission,
    CaptureScenario::SettingsLanSecurity,
    CaptureScenario::SettingsLanguageChoice,
    CaptureScenario::AppRoutingPolicyEditor,
    CaptureScenario::OverviewTopologyDrilldown,
    CaptureScenario::OverviewReconnectMask,
    CaptureScenario::OverviewCardReorder,
    CaptureScenario::ProxiesProbeSettings,
    CaptureScenario::ProxiesSearchHighlight,
    CaptureScenario::ProxiesGroupExpanded,
    CaptureScenario::ProxiesNodeDetailDrawer,
    CaptureScenario::ProxiesCustomNodeModal,
    CaptureScenario::ProxiesUriImportPreview,
    CaptureScenario::ProxiesGroupReorder,
    CaptureScenario::SpeedtestProgressCancel,
    CaptureScenario::SpeedtestDetailsModal,
    CaptureScenario::SpeedtestHistoryComparison,
    CaptureScenario::ProfilesImportModal,
    CaptureScenario::ProfilesDeleteConfirm,
    CaptureScenario::ProfilesSubscriptionError,
    CaptureScenario::ProfilesFilterEditor,
    CaptureScenario::ProfilesAggregatorWizard,
    CaptureScenario::ProfilesAggregatorPreview,
    CaptureScenario::ProfilesScriptSandbox,
    CaptureScenario::ProfilesScriptExportReview,
    CaptureScenario::ProfilesDiffViewer,
    CaptureScenario::ProfilesSnapshotRestoreConfirm,
    CaptureScenario::EditorYamlErrorNavigation,
    CaptureScenario::EditorSnippetInsertion,
    CaptureScenario::EditorLargeDocumentWindow,
    CaptureScenario::RulesSearchHighlight,
    CaptureScenario::RulesListEditor,
    CaptureScenario::RulesStatisticsInspector,
    CaptureScenario::RulesTracerDrawer,
    CaptureScenario::RulesOverrideEditor,
    CaptureScenario::RulesProviderRefreshError,
    CaptureScenario::DnsLeakAlert,
    CaptureScenario::DnsQueryDetails,
    CaptureScenario::DnsFakeIpFlushConfirm,
    CaptureScenario::DnsHostsEditor,
    CaptureScenario::ConnectionsDetailsDrawer,
    CaptureScenario::ConnectionsCloseAllConfirm,
    CaptureScenario::ConnectionsSearchHighlight,
    CaptureScenario::ConnectionsGrouping,
    CaptureScenario::LogsScrollLock,
    CaptureScenario::RuntimeTelemetryObservation,
    CaptureScenario::LogsRedactedExport,
    CaptureScenario::LogsSearchHighlight,
    CaptureScenario::SyncConflictResolver,
    CaptureScenario::SyncRestoreConfirm,
    CaptureScenario::DoctorFailureRecovery,
    CaptureScenario::DoctorRepairProgress,
    CaptureScenario::ShellCommandPalette,
    CaptureScenario::ShellRoutingIntentControl,
    CaptureScenario::ShellRoutingIntentAuthentication,
];

impl CaptureScenario {
    pub fn name(self) -> &'static str {
        match self {
            Self::LifecycleRecoveryPanel => "lifecycle-recovery-panel",
            Self::CoreVersionRollbackConfirm => "core-version-rollback-confirm",
            Self::SettingsPermissionPanel => "settings-permission-panel",
            Self::SettingsPortConflictRepair => "settings-port-conflict-repair",
            Self::SettingsTunPermission => "settings-tun-permission",
            Self::SettingsLanSecurity => "settings-lan-security",
            Self::SettingsLanguageChoice => "settings-language-choice",
            Self::AppRoutingPolicyEditor => "app-routing-policy-editor",
            Self::OverviewTopologyDrilldown => "overview-topology-drilldown",
            Self::OverviewReconnectMask => "overview-reconnect-mask",
            Self::OverviewCardReorder => "overview-card-reorder",
            Self::ProxiesProbeSettings => "proxies-probe-settings",
            Self::ProxiesSearchHighlight => "proxies-search-highlight",
            Self::ProxiesGroupExpanded => "proxies-group-expanded",
            Self::ProxiesNodeDetailDrawer => "proxies-node-detail-drawer",
            Self::ProxiesCustomNodeModal => "proxies-custom-node-modal",
            Self::ProxiesUriImportPreview => "proxies-uri-import-preview",
            Self::ProxiesGroupReorder => "proxies-group-reorder",
            Self::SpeedtestProgressCancel => "speedtest-progress-cancel",
            Self::SpeedtestDetailsModal => "speedtest-details-modal",
            Self::SpeedtestHistoryComparison => "speedtest-history-comparison",
            Self::ProfilesImportModal => "profiles-import-modal",
            Self::ProfilesDeleteConfirm => "profiles-delete-confirm",
            Self::ProfilesSubscriptionError => "profiles-subscription-error",
            Self::ProfilesFilterEditor => "profiles-filter-editor",
            Self::ProfilesAggregatorWizard => "profiles-aggregator-wizard",
            Self::ProfilesAggregatorPreview => "profiles-aggregator-preview",
            Self::ProfilesScriptSandbox => "profiles-script-sandbox",
            Self::ProfilesScriptExportReview => "profiles-script-export-review",
            Self::ProfilesDiffViewer => "profiles-diff-viewer",
            Self::ProfilesSnapshotRestoreConfirm => "profiles-snapshot-restore-confirm",
            Self::EditorYamlErrorNavigation => "editor-yaml-error-navigation",
            Self::EditorSnippetInsertion => "editor-snippet-insertion",
            Self::EditorLargeDocumentWindow => "editor-large-document-window",
            Self::RulesSearchHighlight => "rules-search-highlight",
            Self::RulesListEditor => "rules-list-editor",
            Self::RulesStatisticsInspector => "rules-statistics-inspector",
            Self::RulesTracerDrawer => "rules-tracer-drawer",
            Self::RulesOverrideEditor => "rules-override-editor",
            Self::RulesProviderRefreshError => "rules-provider-refresh-error",
            Self::DnsLeakAlert => "dns-leak-alert",
            Self::DnsQueryDetails => "dns-query-details",
            Self::DnsFakeIpFlushConfirm => "dns-fake-ip-flush-confirm",
            Self::DnsHostsEditor => "dns-hosts-editor",
            Self::ConnectionsDetailsDrawer => "connections-details-drawer",
            Self::ConnectionsCloseAllConfirm => "connections-close-all-confirm",
            Self::ConnectionsSearchHighlight => "connections-search-highlight",
            Self::ConnectionsGrouping => "connections-grouping",
            Self::LogsScrollLock => "logs-scroll-lock",
            Self::RuntimeTelemetryObservation => "runtime-telemetry-observation",
            Self::LogsRedactedExport => "logs-redacted-export",
            Self::LogsSearchHighlight => "logs-search-highlight",
            Self::SyncConflictResolver => "sync-conflict-resolver",
            Self::SyncRestoreConfirm => "sync-restore-confirm",
            Self::DoctorFailureRecovery => "doctor-failure-recovery",
            Self::DoctorRepairProgress => "doctor-repair-progress",
            Self::ShellCommandPalette => "shell-command-palette",
            Self::ShellRoutingIntentControl => "shell-routing-intent-control",
            Self::ShellRoutingIntentAuthentication => "shell-routing-intent-authentication",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        ALL.into_iter().find(|scenario| scenario.name() == value)
    }
}

#[cfg(test)]
#[path = "scenario_tests.rs"]
mod tests;
