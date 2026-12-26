//! The real gesture and pixel outcome of every parity business.
//!
//! Each plan names the page's own control (a typed text editor or an owner
//! action) and the region whose pixels prove the business reached the
//! surface. A business whose control the surface does not carry has no plan
//! at all, so an absent plan is never a fallback for an unimplemented one.

use super::scenario::{CaptureScenario, Outcome, ScenarioPlan, Step};

impl CaptureScenario {
    /// The real gesture and pixel outcome of this business.
    pub fn plan(self) -> ScenarioPlan {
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
        // The lifecycle recovery panel is the doctor's own bootstrap action:
        // the owner publishes a failed observation, and the panel offers the
        // bootstrap that brings the Core back.
        static LIFECYCLE_RECOVERY: [Step; 1] = [Step::Press {
            target: "doctor-bootstrap",
        }];
        // The rollback confirm is the version row's own two-step review: the
        // rollback is armed first, then the confirm carries it out.
        static CORE_VERSION_ROLLBACK: [Step; 2] = [
            Step::Press {
                target: "runtime-rollback",
            },
            Step::Press {
                target: "runtime-confirm",
            },
        ];
        // The LAN security row is the settings row that owns the LAN
        // authentication policy.
        static SETTINGS_LAN_SECURITY: [Step; 1] = [Step::Press {
            target: "setting-lan_security_auth",
        }];
        // The permission panel is the privileged-network regression panel of
        // the Settings page.
        static SETTINGS_PERMISSION: [Step; 1] = [Step::Press {
            target: "settings-permission-run",
        }];
        static OVERVIEW_CARD_REORDER: [Step; 1] = [Step::Press {
            target: "overview-card-up-metrics",
        }];
        // The reconnect mask covers a Core the watchdog is bringing back, so
        // the control the surface offers in that state is the core control's
        // own retry, never the restart that is only offered while running.
        static OVERVIEW_RECONNECT_MASK: [Step; 1] = [Step::Press {
            target: "overview-lifecycle",
        }];
        static PROXIES_GROUP_EXPANDED: [Step; 1] = [Step::Press {
            target: "proxies-group-toggle-AUTO",
        }];
        static PROXIES_NODE_DETAIL: [Step; 1] = [Step::Press {
            target: "proxies-detail-toggle-AUTO-HK-01",
        }];
        // The tracer's query is the request it sends: an empty query is
        // refused by the owner, so the plan types the destination the
        // decision chain answers for before it runs the trace. Preset chips
        // fill both the field and the model, so pressing a preset is the
        // typed query's other real path to the same owner request.
        static RULES_TRACER: [Step; 3] = [
            Step::Press {
                target: "rules-tab-tracer",
            },
            Type {
                target: "rules-tracer-query",
                value: "github.com",
            },
            Step::Press {
                target: "rules-tracer-run",
            },
        ];
        static RULES_OVERRIDE: [Step; 4] = [
            Step::Press {
                target: "rules-tab-tracer",
            },
            Type {
                target: "rules-tracer-query",
                value: "github.com",
            },
            Step::Press {
                target: "rules-tracer-run",
            },
            Step::Press {
                target: "rules-override-prepare",
            },
        ];
        // The provider refresh is a two-step review: the press opens the
        // review naming the providers, the confirm carries it out, and the
        // owner answers with the failure the business is named for.
        static RULES_PROVIDER_REFRESH: [Step; 3] = [
            Step::Press {
                target: "rules-tab-providers",
            },
            Step::Press {
                target: "rules-provider-refresh",
            },
            Step::Press {
                target: "rules-provider-refresh-confirm",
            },
        ];
        static RUNTIME_TELEMETRY: [Step; 1] = [Step::Press {
            target: "runtime-check",
        }];
        static SHELL_ROUTING_INTENT: [Step; 2] = [
            Step::Press {
                target: "routing-mode-global",
            },
            Step::Press {
                target: "routing-confirm",
            },
        ];
        static SHELL_ROUTING_INTENT_AUTH: [Step; 1] = [Step::Press {
            target: "routing-refresh",
        }];
        static SPEEDTEST_PROGRESS_CANCEL: [Step; 2] = [
            Step::Press {
                target: "proxies-speedtest-start",
            },
            Step::Press {
                target: "proxies-speedtest-cancel",
            },
        ];
        static DNS_LEAK_ALERT: [Step; 1] = [Step::Press {
            target: "dns-leak-probe",
        }];
        // The grouping mode is a selection: the segmented item's own
        // rendered state (background, border, label tone) is what changes
        // on the surface. The rows container is not the anchor — in the
        // compact viewport it lies entirely below the fold, and a region
        // that cannot be seen cannot prove anything.
        static CONNECTIONS_GROUPING: [Step; 1] = [Step::Press {
            target: "connections-grouping-by_host",
        }];
        static SYNC_RESTORE: [Step; 2] = [
            Step::Press {
                target: "snapshot-restore-profile-1-snap-20261020",
            },
            Step::Press {
                target: "snapshot-restore-confirm",
            },
        ];
        match self {
            Self::ConnectionsSearchHighlight => ScenarioPlan {
                steps: &CONNECTIONS_SEARCH,
                outcome: Changed {
                    // The search summary line ("Showing 1 of 6
                    // connections") is the visible outcome of the search:
                    // it appears where the empty line was. The rows
                    // themselves sit below the compact fold, where no
                    // pixel change can be observed.
                    anchor: "connections-search-summary",
                },
            },
            Self::LogsSearchHighlight => ScenarioPlan {
                steps: &LOGS_SEARCH,
                outcome: Changed {
                    anchor: "log-viewport",
                },
            },
            Self::ProxiesSearchHighlight => ScenarioPlan {
                steps: &PROXIES_SEARCH,
                outcome: Changed {
                    anchor: "proxies-rows",
                },
            },
            Self::RulesSearchHighlight => ScenarioPlan {
                steps: &RULES_SEARCH,
                outcome: Changed {
                    anchor: "rules-viewport",
                },
            },
            Self::ConnectionsCloseAllConfirm => ScenarioPlan {
                steps: &CONNECTIONS_CLOSE_ALL,
                outcome: Outcome::Visible {
                    anchor: "connections-close-all-dialog",
                },
            },
            Self::OverviewTopologyDrilldown => ScenarioPlan {
                steps: &OVERVIEW_TOPOLOGY_RULES,
                outcome: Outcome::Visible {
                    anchor: "rules-viewport",
                },
            },
            Self::SpeedtestDetailsModal => ScenarioPlan {
                steps: &SPEEDTEST_DETAILS_OPEN,
                outcome: Outcome::Visible {
                    anchor: "runtime-speedtest-details",
                },
            },
            Self::SpeedtestHistoryComparison => ScenarioPlan {
                steps: &SPEEDTEST_HISTORY_OPEN,
                outcome: Outcome::Visible {
                    anchor: "runtime-speedtest-history",
                },
            },
            Self::ProxiesGroupReorder => ScenarioPlan {
                steps: &PROXIES_GROUP_REORDER,
                outcome: Outcome::Visible {
                    anchor: "proxies-order-review",
                },
            },
            Self::SyncConflictResolver => ScenarioPlan {
                steps: &SYNC_CONFLICT_OPEN,
                outcome: Outcome::Visible {
                    anchor: "sync-conflict-detail",
                },
            },
            Self::RulesListEditor => ScenarioPlan {
                steps: &RULES_LIST_EDITOR_STAGE,
                outcome: Outcome::Visible {
                    anchor: "rules-list-preview",
                },
            },
            Self::RulesStatisticsInspector => ScenarioPlan {
                steps: &RULES_STATS_INSPECT,
                outcome: Changed {
                    anchor: "rules-stats-feedback",
                },
            },
            Self::AppRoutingPolicyEditor => ScenarioPlan {
                steps: &APP_ROUTING_MODE_ALL,
                outcome: Changed {
                    anchor: "routing-feedback",
                },
            },
            Self::ProxiesProbeSettings => ScenarioPlan {
                steps: &PROXIES_PROBE_SETTINGS_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-probe-settings-editor",
                },
            },
            Self::ProxiesCustomNodeModal => ScenarioPlan {
                steps: &PROXIES_CUSTOM_NODE_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-custom-node-modal",
                },
            },
            Self::ProxiesUriImportPreview => ScenarioPlan {
                steps: &PROXIES_URI_IMPORT_OPEN,
                outcome: Outcome::Visible {
                    anchor: "proxies-uri-import-modal",
                },
            },
            Self::EditorYamlErrorNavigation => ScenarioPlan {
                steps: &EDITOR_YAML_ERROR_JUMP,
                outcome: Outcome::Visible {
                    anchor: "editor-buffer-panel",
                },
            },
            Self::EditorSnippetInsertion => ScenarioPlan {
                steps: &EDITOR_SNIPPET_INSERT,
                outcome: Changed {
                    anchor: "editor-buffer-panel",
                },
            },
            Self::ConnectionsDetailsDrawer => ScenarioPlan {
                steps: &CONNECTIONS_DETAILS,
                outcome: Outcome::Visible {
                    anchor: "connections-rows",
                },
            },
            Self::LogsScrollLock => ScenarioPlan {
                steps: &LOGS_FOLLOW,
                outcome: Changed {
                    anchor: "logs-follow-toggle",
                },
            },
            Self::LogsRedactedExport => ScenarioPlan {
                steps: &LOGS_EXPORT,
                outcome: Outcome::Visible {
                    anchor: "logs-export",
                },
            },
            Self::DoctorFailureRecovery => ScenarioPlan {
                steps: &DOCTOR_RETRY,
                outcome: Changed {
                    anchor: "doctor-feedback",
                },
            },
            Self::DoctorRepairProgress => ScenarioPlan {
                steps: &DOCTOR_REPAIR,
                outcome: Changed {
                    anchor: "doctor-feedback",
                },
            },
            Self::ShellCommandPalette => ScenarioPlan {
                steps: &SHELL_PALETTE,
                outcome: Outcome::Visible {
                    anchor: "shell-navigation-preview",
                },
            },
            Self::SettingsPortConflictRepair => ScenarioPlan {
                steps: &SETTINGS_PORT_CONFLICT_REPAIR,
                outcome: Changed {
                    anchor: "settings-port-conflict-lines",
                },
            },
            Self::SettingsTunPermission => ScenarioPlan {
                steps: &SETTINGS_TUN_PERMISSION,
                outcome: Changed {
                    anchor: "settings-tun-permission-status",
                },
            },
            Self::SettingsLanguageChoice => ScenarioPlan {
                steps: &SETTINGS_LANGUAGE_CHOICE,
                outcome: Changed {
                    anchor: "settings-language-language_simplified_chinese",
                },
            },
            Self::DnsQueryDetails => ScenarioPlan {
                steps: &DNS_QUERY_DETAILS,
                outcome: Changed {
                    anchor: "dns-query-status",
                },
            },
            Self::DnsFakeIpFlushConfirm => ScenarioPlan {
                steps: &DNS_FAKE_IP_FLUSH_CONFIRM,
                outcome: Changed {
                    anchor: "dns-viewport",
                },
            },
            Self::DnsHostsEditor => ScenarioPlan {
                steps: &DNS_HOSTS_EDITOR,
                outcome: Changed {
                    anchor: "dns-host-apply",
                },
            },
            Self::ProfilesImportModal => ScenarioPlan {
                steps: &PROFILES_IMPORT,
                outcome: Outcome::Visible {
                    anchor: "profile-import-modal",
                },
            },
            Self::ProfilesDeleteConfirm => ScenarioPlan {
                steps: &PROFILES_DELETE,
                outcome: Changed {
                    anchor: "profiles-catalog-rows",
                },
            },
            Self::ProfilesSubscriptionError => ScenarioPlan {
                steps: &PROFILES_SUBSCRIPTION_ERROR,
                outcome: Outcome::Visible {
                    anchor: "profile-refresh-result",
                },
            },
            Self::ProfilesFilterEditor => ScenarioPlan {
                steps: &PROFILES_FILTER_EDIT,
                outcome: Changed {
                    anchor: "profile-filter-editor",
                },
            },
            Self::ProfilesAggregatorWizard => ScenarioPlan {
                steps: &PROFILES_AGGREGATOR_OPEN,
                outcome: Outcome::Visible {
                    anchor: "profiles-aggregator-wizard",
                },
            },
            Self::ProfilesAggregatorPreview => ScenarioPlan {
                steps: &PROFILES_AGGREGATOR_PREVIEW,
                outcome: Changed {
                    anchor: "aggregation-preview",
                },
            },
            Self::ProfilesScriptSandbox => ScenarioPlan {
                steps: &PROFILES_SCRIPT_SANDBOX,
                outcome: Changed {
                    anchor: "script-workbench-report",
                },
            },
            Self::ProfilesScriptExportReview => ScenarioPlan {
                steps: &PROFILES_SCRIPT_EXPORT,
                outcome: Changed {
                    anchor: "script-workbench-report",
                },
            },
            Self::ProfilesDiffViewer => ScenarioPlan {
                steps: &PROFILES_DIFF,
                outcome: Outcome::Visible {
                    anchor: "snapshot-diff-panel",
                },
            },
            Self::ProfilesSnapshotRestoreConfirm => ScenarioPlan {
                steps: &PROFILES_RESTORE,
                outcome: Changed {
                    anchor: "snapshot-restore-review",
                },
            },
            Self::EditorLargeDocumentWindow => ScenarioPlan {
                steps: &EDITOR_LARGE_DOCUMENT,
                outcome: Changed {
                    anchor: "editor-buffer-panel",
                },
            },
            Self::LifecycleRecoveryPanel => ScenarioPlan {
                steps: &LIFECYCLE_RECOVERY,
                outcome: Changed {
                    anchor: "doctor-viewport",
                },
            },
            Self::CoreVersionRollbackConfirm => ScenarioPlan {
                steps: &CORE_VERSION_ROLLBACK,
                outcome: Changed {
                    anchor: "runtime-viewport",
                },
            },
            Self::SettingsPermissionPanel => ScenarioPlan {
                steps: &SETTINGS_PERMISSION,
                outcome: Changed {
                    anchor: "settings-permission-panel",
                },
            },
            Self::SettingsLanSecurity => ScenarioPlan {
                steps: &SETTINGS_LAN_SECURITY,
                outcome: Changed {
                    anchor: "setting-row-lan_security_auth",
                },
            },
            Self::OverviewCardReorder => ScenarioPlan {
                steps: &OVERVIEW_CARD_REORDER,
                outcome: Changed {
                    anchor: "overview-cards-band",
                },
            },
            Self::OverviewReconnectMask => ScenarioPlan {
                steps: &OVERVIEW_RECONNECT_MASK,
                outcome: Changed {
                    anchor: "overview-lifecycle-readout",
                },
            },
            Self::ProxiesGroupExpanded => ScenarioPlan {
                steps: &PROXIES_GROUP_EXPANDED,
                outcome: Changed {
                    anchor: "proxies-rows",
                },
            },
            Self::ProxiesNodeDetailDrawer => ScenarioPlan {
                steps: &PROXIES_NODE_DETAIL,
                outcome: Changed {
                    anchor: "proxies-rows",
                },
            },
            Self::RulesTracerDrawer => ScenarioPlan {
                steps: &RULES_TRACER,
                outcome: Changed {
                    anchor: "rules-tracer-panel",
                },
            },
            Self::RulesOverrideEditor => ScenarioPlan {
                steps: &RULES_OVERRIDE,
                outcome: Changed {
                    anchor: "rules-tracer-panel",
                },
            },
            Self::RulesProviderRefreshError => ScenarioPlan {
                steps: &RULES_PROVIDER_REFRESH,
                outcome: Changed {
                    anchor: "rules-viewport",
                },
            },
            Self::RuntimeTelemetryObservation => ScenarioPlan {
                steps: &RUNTIME_TELEMETRY,
                outcome: Changed {
                    anchor: "runtime-viewport",
                },
            },
            Self::ShellRoutingIntentControl => ScenarioPlan {
                steps: &SHELL_ROUTING_INTENT,
                outcome: Changed {
                    anchor: "routing-current",
                },
            },
            Self::ShellRoutingIntentAuthentication => ScenarioPlan {
                steps: &SHELL_ROUTING_INTENT_AUTH,
                outcome: Changed {
                    anchor: "routing-current",
                },
            },
            Self::SpeedtestProgressCancel => ScenarioPlan {
                steps: &SPEEDTEST_PROGRESS_CANCEL,
                outcome: Changed {
                    anchor: "proxies-speedtest-phase",
                },
            },
            Self::DnsLeakAlert => ScenarioPlan {
                steps: &DNS_LEAK_ALERT,
                outcome: Changed {
                    anchor: "dns-viewport",
                },
            },
            Self::ConnectionsGrouping => ScenarioPlan {
                steps: &CONNECTIONS_GROUPING,
                outcome: Changed {
                    anchor: "connections-grouping-by_host",
                },
            },
            Self::SyncRestoreConfirm => ScenarioPlan {
                steps: &SYNC_RESTORE,
                outcome: Changed {
                    anchor: "snapshot-restore-review",
                },
            },
        }
    }
}
