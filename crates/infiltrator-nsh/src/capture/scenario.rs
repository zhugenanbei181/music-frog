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

const ALL: [CaptureScenario; 59] = [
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

    /// The real gesture and pixel outcome of this business, when the surface
    /// carries an actionable activation for it.
    pub fn plan(self) -> Option<ScenarioPlan> {
        use Outcome::Changed;
        use Step::Type;
        static CONNECTIONS_SEARCH: [Step; 1] = [Type {
            target: "connections-search",
            value: "github",
        }];
        static LOGS_SEARCH: [Step; 1] = [Type {
            target: "logs-search",
            value: "Fake-IP",
        }];
        static PROXIES_SEARCH: [Step; 1] = [Type {
            target: "proxies-search",
            value: "Tokyo",
        }];
        static RULES_SEARCH: [Step; 1] = [Type {
            target: "rules-search",
            value: "github",
        }];
        static CONNECTIONS_CLOSE_ALL: [Step; 1] = [Step::Press {
            target: "connections-close-all",
        }];
        static OVERVIEW_TOPOLOGY_RULES: [Step; 1] = [Step::Press {
            target: "overview-topology-stage-rule_set",
        }];
        static SPEEDTEST_DETAILS_OPEN: [Step; 1] = [Step::Press {
            target: "runtime-speedtest-details-open",
        }];
        static SPEEDTEST_HISTORY_OPEN: [Step; 1] = [Step::Press {
            target: "runtime-speedtest-history-open",
        }];
        static PROXIES_GROUP_REORDER: [Step; 1] = [Step::Press {
            target: "proxies-group-up-AUTO",
        }];
        static SYNC_CONFLICT_OPEN: [Step; 1] = [Step::Press {
            target: "sync-conflict-open",
        }];
        static RULES_LIST_EDITOR_STAGE: [Step; 1] = [Step::Press {
            target: "rules-list-stage-toggle",
        }];
        static RULES_STATS_INSPECT: [Step; 1] = [Step::Press {
            target: "rules-stats-inspect",
        }];
        static APP_ROUTING_MODE_ALL: [Step; 1] = [Step::Press {
            target: "routing-mode-all",
        }];
        static PROXIES_PROBE_SETTINGS_OPEN: [Step; 1] = [Step::Press {
            target: "proxies-probe-settings-open",
        }];
        static PROXIES_CUSTOM_NODE_OPEN: [Step; 1] = [Step::Press {
            target: "proxies-custom-node-open",
        }];
        static PROXIES_URI_IMPORT_OPEN: [Step; 1] = [Step::Press {
            target: "proxies-uri-import-open",
        }];
        static EDITOR_YAML_ERROR_JUMP: [Step; 1] = [Step::Press {
            target: "editor-diagnostic-0",
        }];
        static EDITOR_SNIPPET_INSERT: [Step; 1] = [Step::Press {
            target: "editor-snippet-ss",
        }];
        static CONNECTIONS_DETAILS: [Step; 1] = [Step::Press {
            target: "connections-details-drawer",
        }];
        static LOGS_FOLLOW: [Step; 1] = [Step::Press {
            target: "logs-follow-toggle",
        }];
        static LOGS_EXPORT: [Step; 1] = [Step::Press {
            target: "logs-export",
        }];
        static DOCTOR_RETRY: [Step; 1] = [Step::Press {
            target: "doctor-diagnose",
        }];
        static DOCTOR_REPAIR: [Step; 1] = [Step::Press {
            target: "doctor-repair-all",
        }];
        static SHELL_PALETTE: [Step; 1] = [Step::Press {
            target: "shell-navigation-search",
        }];
        static SETTINGS_PORT_CONFLICT_REPAIR: [Step; 1] = [Step::Press {
            target: "settings-port-conflict-repair",
        }];
        static SETTINGS_TUN_PERMISSION: [Step; 2] = [
            Step::Press {
                target: "settings-tun-permission-open",
            },
            Step::Press {
                target: "settings-tun-permission-confirm",
            },
        ];
        static SETTINGS_LANGUAGE_CHOICE: [Step; 1] = [Step::Press {
            target: "settings-language-language_simplified_chinese",
        }];
        static DNS_QUERY_DETAILS: [Step; 3] = [
            Step::Press {
                target: "dns-query-open",
            },
            Type {
                target: "dns-query-name",
                value: "example.com",
            },
            Step::Press {
                target: "dns-query-run",
            },
        ];
        static DNS_FAKE_IP_FLUSH_CONFIRM: [Step; 2] = [
            Step::Press {
                target: "dns-fake-ip-flush-open",
            },
            Step::Press {
                target: "dns-fake-ip-flush-confirm",
            },
        ];
        static DNS_HOSTS_EDITOR: [Step; 5] = [
            Step::Press {
                target: "dns-hosts-open",
            },
            Type {
                target: "dns-host-domain",
                value: "example.com",
            },
            Type {
                target: "dns-host-address",
                value: "192.0.2.1",
            },
            Step::Press {
                target: "dns-host-commit",
            },
            Step::Press {
                target: "dns-host-apply",
            },
        ];
        static PROFILES_IMPORT: [Step; 1] = [Step::Press {
            target: "profiles-import-open",
        }];
        static PROFILES_DELETE: [Step; 2] = [
            Step::Press {
                target: "profiles-delete-open-profile-2",
            },
            Step::Press {
                target: "profiles-delete-confirm-profile-2",
            },
        ];
        static PROFILES_SUBSCRIPTION_ERROR: [Step; 1] = [Step::Press {
            target: "profile-refresh",
        }];
        static PROFILES_FILTER_EDIT: [Step; 2] = [
            Step::Press {
                target: "profile-filter-open-profile-2",
            },
            Type {
                target: "profile-filter-include",
                value: "example.com",
            },
        ];
        static PROFILES_AGGREGATOR_OPEN: [Step; 1] = [Step::Press {
            target: "profiles-aggregator-open",
        }];
        static PROFILES_AGGREGATOR_PREVIEW: [Step; 3] = [
            Step::Press {
                target: "profiles-aggregator-open",
            },
            Type {
                target: "aggregation-target",
                value: "Capture Merge",
            },
            Step::Press {
                target: "aggregation-preview-run",
            },
        ];
        static PROFILES_SCRIPT_SANDBOX: [Step; 3] = [
            Step::Press {
                target: "editor-tab-script",
            },
            Step::Press {
                target: "script-preset-streaming-groups",
            },
            Step::Press {
                target: "script-sandbox-run",
            },
        ];
        static PROFILES_SCRIPT_EXPORT: [Step; 3] = [
            Step::Press {
                target: "editor-tab-script",
            },
            Step::Press {
                target: "script-preset-streaming-groups",
            },
            Step::Press {
                target: "script-export-prepare",
            },
        ];
        static PROFILES_DIFF: [Step; 2] = [
            Step::Press {
                target: "editor-tab-history",
            },
            Step::Press {
                target: "snapshot-diff-profile-1-snap-20261020",
            },
        ];
        static PROFILES_RESTORE: [Step; 3] = [
            Step::Press {
                target: "editor-tab-history",
            },
            Step::Press {
                target: "snapshot-restore-profile-1-snap-20261020",
            },
            Step::Press {
                target: "snapshot-restore-confirm",
            },
        ];
        static EDITOR_LARGE_DOCUMENT: [Step; 1] = [Step::Press {
            target: "editor-diagnostic-0",
        }];
        match self {
            Self::ConnectionsSearchHighlight => Some(ScenarioPlan {
                steps: &CONNECTIONS_SEARCH,
                outcome: Changed {
                    anchor: "connections-rows",
                },
            }),
            Self::LogsSearchHighlight => Some(ScenarioPlan {
                steps: &LOGS_SEARCH,
                outcome: Changed {
                    anchor: "log-viewport",
                },
            }),
            Self::ProxiesSearchHighlight => Some(ScenarioPlan {
                steps: &PROXIES_SEARCH,
                outcome: Changed {
                    anchor: "proxies-rows",
                },
            }),
            Self::RulesSearchHighlight => Some(ScenarioPlan {
                steps: &RULES_SEARCH,
                outcome: Changed {
                    anchor: "rules-viewport",
                },
            }),
            Self::ConnectionsCloseAllConfirm => Some(ScenarioPlan {
                steps: &CONNECTIONS_CLOSE_ALL,
                outcome: Outcome::Visible {
                    anchor: "connections-close-all-dialog",
                },
            }),
            Self::OverviewTopologyDrilldown => Some(ScenarioPlan {
                steps: &OVERVIEW_TOPOLOGY_RULES,
                outcome: Outcome::Visible {
                    anchor: "rules-viewport",
                },
            }),
            Self::SpeedtestDetailsModal => Some(ScenarioPlan {
                steps: &SPEEDTEST_DETAILS_OPEN,
                outcome: Outcome::Visible {
                    anchor: "runtime-speedtest-details",
                },
            }),
            Self::SpeedtestHistoryComparison => Some(ScenarioPlan {
                steps: &SPEEDTEST_HISTORY_OPEN,
                outcome: Outcome::Visible {
                    anchor: "runtime-speedtest-history",
                },
            }),
            Self::ProxiesGroupReorder => Some(ScenarioPlan {
                steps: &PROXIES_GROUP_REORDER,
                outcome: Outcome::Visible {
                    anchor: "proxies-order-review",
                },
            }),
            Self::SyncConflictResolver => Some(ScenarioPlan {
                steps: &SYNC_CONFLICT_OPEN,
                outcome: Outcome::Visible {
                    anchor: "sync-conflict-detail",
                },
            }),
            Self::RulesListEditor => Some(ScenarioPlan {
                steps: &RULES_LIST_EDITOR_STAGE,
                outcome: Outcome::Visible {
                    anchor: "rules-list-preview",
                },
            }),
            Self::RulesStatisticsInspector => Some(ScenarioPlan {
                steps: &RULES_STATS_INSPECT,
                outcome: Changed {
                    anchor: "rules-stats-feedback",
                },
            }),
            Self::AppRoutingPolicyEditor => Some(ScenarioPlan {
                steps: &APP_ROUTING_MODE_ALL,
                outcome: Changed {
                    anchor: "routing-feedback",
                },
            }),
            Self::ProxiesProbeSettings => Some(ScenarioPlan {
                steps: &PROXIES_PROBE_SETTINGS_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-probe-settings-editor",
                },
            }),
            Self::ProxiesCustomNodeModal => Some(ScenarioPlan {
                steps: &PROXIES_CUSTOM_NODE_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-custom-node-modal",
                },
            }),
            Self::ProxiesUriImportPreview => Some(ScenarioPlan {
                steps: &PROXIES_URI_IMPORT_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-uri-import-modal",
                },
            }),
            Self::EditorYamlErrorNavigation => Some(ScenarioPlan {
                steps: &EDITOR_YAML_ERROR_JUMP,
                outcome: Outcome::Visible {
                    anchor: "editor-buffer-panel",
                },
            }),
            Self::EditorSnippetInsertion => Some(ScenarioPlan {
                steps: &EDITOR_SNIPPET_INSERT,
                outcome: Changed {
                    anchor: "editor-buffer-panel",
                },
            }),
            Self::ConnectionsDetailsDrawer => Some(ScenarioPlan {
                steps: &CONNECTIONS_DETAILS,
                outcome: Outcome::Visible {
                    anchor: "connections-rows",
                },
            }),
            Self::LogsScrollLock => Some(ScenarioPlan {
                steps: &LOGS_FOLLOW,
                outcome: Changed {
                    anchor: "logs-follow-toggle",
                },
            }),
            Self::LogsRedactedExport => Some(ScenarioPlan {
                steps: &LOGS_EXPORT,
                outcome: Outcome::Visible {
                    anchor: "logs-export",
                },
            }),
            Self::DoctorFailureRecovery => Some(ScenarioPlan {
                steps: &DOCTOR_RETRY,
                outcome: Changed {
                    anchor: "doctor-feedback",
                },
            }),
            Self::DoctorRepairProgress => Some(ScenarioPlan {
                steps: &DOCTOR_REPAIR,
                outcome: Changed {
                    anchor: "doctor-feedback",
                },
            }),
            Self::ShellCommandPalette => Some(ScenarioPlan {
                steps: &SHELL_PALETTE,
                outcome: Outcome::Visible {
                    anchor: "shell-navigation-preview",
                },
            }),
            Self::SettingsPortConflictRepair => Some(ScenarioPlan {
                steps: &SETTINGS_PORT_CONFLICT_REPAIR,
                outcome: Changed {
                    anchor: "settings-port-conflict-lines",
                },
            }),
            Self::SettingsTunPermission => Some(ScenarioPlan {
                steps: &SETTINGS_TUN_PERMISSION,
                outcome: Changed {
                    anchor: "settings-tun-permission-status",
                },
            }),
            Self::SettingsLanguageChoice => Some(ScenarioPlan {
                steps: &SETTINGS_LANGUAGE_CHOICE,
                outcome: Changed {
                    anchor: "settings-language-language_simplified_chinese",
                },
            }),
            Self::DnsQueryDetails => Some(ScenarioPlan {
                steps: &DNS_QUERY_DETAILS,
                outcome: Changed {
                    anchor: "dns-query-status",
                },
            }),
            Self::DnsFakeIpFlushConfirm => Some(ScenarioPlan {
                steps: &DNS_FAKE_IP_FLUSH_CONFIRM,
                outcome: Changed {
                    anchor: "dns-viewport",
                },
            }),
            Self::DnsHostsEditor => Some(ScenarioPlan {
                steps: &DNS_HOSTS_EDITOR,
                outcome: Changed {
                    anchor: "dns-host-apply",
                },
            }),
            Self::ProfilesImportModal => Some(ScenarioPlan {
                steps: &PROFILES_IMPORT,
                outcome: Outcome::Visible {
                    anchor: "profile-import-modal",
                },
            }),
            Self::ProfilesDeleteConfirm => Some(ScenarioPlan {
                steps: &PROFILES_DELETE,
                outcome: Changed {
                    anchor: "profiles-catalog-rows",
                },
            }),
            Self::ProfilesSubscriptionError => Some(ScenarioPlan {
                steps: &PROFILES_SUBSCRIPTION_ERROR,
                outcome: Outcome::Visible {
                    anchor: "profile-refresh-result",
                },
            }),
            Self::ProfilesFilterEditor => Some(ScenarioPlan {
                steps: &PROFILES_FILTER_EDIT,
                outcome: Changed {
                    anchor: "profile-filter-editor",
                },
            }),
            Self::ProfilesAggregatorWizard => Some(ScenarioPlan {
                steps: &PROFILES_AGGREGATOR_OPEN,
                outcome: Outcome::Visible {
                    anchor: "profiles-aggregator-wizard",
                },
            }),
            Self::ProfilesAggregatorPreview => Some(ScenarioPlan {
                steps: &PROFILES_AGGREGATOR_PREVIEW,
                outcome: Changed {
                    anchor: "aggregation-preview",
                },
            }),
            Self::ProfilesScriptSandbox => Some(ScenarioPlan {
                steps: &PROFILES_SCRIPT_SANDBOX,
                outcome: Changed {
                    anchor: "script-workbench-report",
                },
            }),
            Self::ProfilesScriptExportReview => Some(ScenarioPlan {
                steps: &PROFILES_SCRIPT_EXPORT,
                outcome: Changed {
                    anchor: "script-workbench-report",
                },
            }),
            Self::ProfilesDiffViewer => Some(ScenarioPlan {
                steps: &PROFILES_DIFF,
                outcome: Outcome::Visible {
                    anchor: "snapshot-diff-panel",
                },
            }),
            Self::ProfilesSnapshotRestoreConfirm => Some(ScenarioPlan {
                steps: &PROFILES_RESTORE,
                outcome: Changed {
                    anchor: "snapshot-restore-review",
                },
            }),
            Self::EditorLargeDocumentWindow => Some(ScenarioPlan {
                steps: &EDITOR_LARGE_DOCUMENT,
                outcome: Changed {
                    anchor: "editor-buffer-panel",
                },
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "scenario_tests.rs"]
mod tests;
