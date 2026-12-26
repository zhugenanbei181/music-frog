//! Unit tests for the NSH capture scenario catalogue and plans.

use super::{ALL, CaptureScenario, Outcome, Step};
use std::collections::HashSet;

#[test]
fn catalogue_names_are_unique_and_round_trip_through_parse() {
    let mut names = HashSet::new();
    for scenario in ALL {
        let name = scenario.name();
        assert!(names.insert(name), "duplicate scenario name {name}");
        assert_eq!(CaptureScenario::parse(name), Some(scenario));
    }
    assert_eq!(CaptureScenario::parse("not-a-capture-scenario"), None);
}

#[test]
fn topology_plan_presses_the_rule_stage_and_anchors_the_rules_viewport() {
    let plan = CaptureScenario::OverviewTopologyDrilldown.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "overview-topology-stage-rule_set",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "rules-viewport",
        }
    );
}

#[test]
fn speedtest_plans_open_their_owner_backed_dialogs() {
    for (scenario, target, anchor) in [
        (
            CaptureScenario::SpeedtestDetailsModal,
            "runtime-speedtest-details-open",
            "runtime-speedtest-details",
        ),
        (
            CaptureScenario::SpeedtestHistoryComparison,
            "runtime-speedtest-history-open",
            "runtime-speedtest-history",
        ),
    ] {
        let plan = scenario.plan();
        assert_eq!(plan.steps, &[Step::Press { target }]);
        assert_eq!(plan.outcome, Outcome::Visible { anchor });
    }
}

#[test]
fn proxies_group_reorder_plan_opens_the_typed_review() {
    let plan = CaptureScenario::ProxiesGroupReorder.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "proxies-group-up-AUTO",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "proxies-order-review",
        }
    );
}

#[test]
fn sync_conflict_plan_opens_the_local_review() {
    let plan = CaptureScenario::SyncConflictResolver.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "sync-conflict-open",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "sync-conflict-detail",
        }
    );
}

#[test]
fn rules_list_editor_plan_stages_a_draft_preview() {
    let plan = CaptureScenario::RulesListEditor.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "rules-list-stage-toggle",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "rules-list-preview",
        }
    );
}

#[test]
fn rules_statistics_inspector_plan_audits_the_observed_rows() {
    let plan = CaptureScenario::RulesStatisticsInspector.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "rules-stats-inspect",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Changed {
            anchor: "rules-stats-feedback",
        }
    );
}

#[test]
fn batch_one_plans_have_real_controls_and_outcomes() {
    for (scenario, target) in [
        (
            CaptureScenario::ConnectionsDetailsDrawer,
            "connections-details-drawer",
        ),
        (CaptureScenario::LogsScrollLock, "logs-follow-toggle"),
        (CaptureScenario::LogsRedactedExport, "logs-export"),
        (CaptureScenario::DoctorFailureRecovery, "doctor-diagnose"),
        (CaptureScenario::DoctorRepairProgress, "doctor-repair-all"),
        (
            CaptureScenario::ShellCommandPalette,
            "shell-navigation-search",
        ),
    ] {
        let plan = scenario.plan();
        assert!(
            plan.steps
                .iter()
                .any(|step| matches!(step, Step::Press { target: found } if *found == target))
        );
    }
    // Every business in the catalogue carries a plan: a business the
    // surface cannot activate has no plan at all, so an absent plan is
    // never a fallback for an unimplemented one.
    for scenario in super::ALL {
        assert!(
            !matches!(scenario.plan().outcome, Outcome::Visible { anchor: "" }),
            "{scenario:?} must anchor a real region"
        );
    }
}

#[test]
fn batch_two_settings_and_dns_plans_use_verified_controls_and_anchors() {
    let cases = [
        (
            CaptureScenario::SettingsPortConflictRepair,
            &[Step::Press {
                target: "settings-port-conflict-repair",
            }][..],
            Outcome::Changed {
                anchor: "settings-port-conflict-lines",
            },
        ),
        (
            CaptureScenario::SettingsTunPermission,
            &[
                Step::Press {
                    target: "settings-tun-permission-open",
                },
                Step::Press {
                    target: "settings-tun-permission-confirm",
                },
            ][..],
            Outcome::Changed {
                anchor: "settings-tun-permission-status",
            },
        ),
        (
            CaptureScenario::SettingsLanguageChoice,
            &[Step::Press {
                target: "settings-language-language_simplified_chinese",
            }][..],
            Outcome::Changed {
                anchor: "settings-language-language_simplified_chinese",
            },
        ),
        (
            CaptureScenario::DnsQueryDetails,
            &[
                Step::Press {
                    target: "dns-query-open",
                },
                Step::Type {
                    target: "dns-query-name",
                    value: "example.com",
                },
                Step::Press {
                    target: "dns-query-run",
                },
            ][..],
            Outcome::Changed {
                anchor: "dns-query-status",
            },
        ),
        (
            CaptureScenario::DnsFakeIpFlushConfirm,
            &[
                Step::Press {
                    target: "dns-fake-ip-flush-open",
                },
                Step::Press {
                    target: "dns-fake-ip-flush-confirm",
                },
            ][..],
            Outcome::Changed {
                anchor: "dns-viewport",
            },
        ),
        (
            CaptureScenario::DnsHostsEditor,
            &[
                Step::Press {
                    target: "dns-hosts-open",
                },
                Step::Type {
                    target: "dns-host-domain",
                    value: "example.com",
                },
                Step::Type {
                    target: "dns-host-address",
                    value: "192.0.2.1",
                },
                Step::Press {
                    target: "dns-host-commit",
                },
                Step::Press {
                    target: "dns-host-apply",
                },
            ][..],
            Outcome::Changed {
                anchor: "dns-host-apply",
            },
        ),
    ];
    for (scenario, steps, outcome) in cases {
        let plan = scenario.plan();
        assert_eq!(plan.steps, steps);
        assert_eq!(plan.outcome, outcome);
    }
}

#[test]
fn app_routing_policy_editor_plan_presses_a_mode_and_anchors_the_feedback() {
    let plan = CaptureScenario::AppRoutingPolicyEditor.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "routing-mode-all",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Changed {
            anchor: "routing-feedback",
        }
    );
}

#[test]
fn proxies_probe_settings_plan_opens_the_typed_editor() {
    let plan = CaptureScenario::ProxiesProbeSettings.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "proxies-probe-settings-open",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "proxies-probe-settings-editor",
        }
    );
}

#[test]
fn proxies_custom_node_and_uri_import_plans_open_their_typed_dialogs() {
    for (scenario, target, anchor) in [
        (
            CaptureScenario::ProxiesCustomNodeModal,
            "proxies-custom-node-open",
            "proxies-custom-node-modal",
        ),
        (
            CaptureScenario::ProxiesUriImportPreview,
            "proxies-uri-import-open",
            "proxies-uri-import-modal",
        ),
    ] {
        let plan = scenario.plan();
        assert_eq!(plan.steps, &[Step::Press { target }]);
        assert_eq!(plan.outcome, Outcome::Visible { anchor });
    }
}

#[test]
fn editor_yaml_error_plan_jumps_to_the_first_diagnostic() {
    let plan = CaptureScenario::EditorYamlErrorNavigation.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "editor-diagnostic-0",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Visible {
            anchor: "editor-buffer-panel",
        }
    );
}

#[test]
fn editor_snippet_plan_presses_the_catalogue_and_changes_the_editor() {
    let plan = CaptureScenario::EditorSnippetInsertion.plan();
    assert_eq!(
        plan.steps,
        &[Step::Press {
            target: "editor-snippet-ss",
        }]
    );
    assert_eq!(
        plan.outcome,
        Outcome::Changed {
            anchor: "editor-buffer-panel",
        }
    );
}

#[test]
fn batch_three_profiles_and_editor_plans_use_real_controls() {
    let cases: [(&str, CaptureScenario, &[Step], Outcome); 11] = [
        (
            "import",
            CaptureScenario::ProfilesImportModal,
            &[Step::Press {
                target: "profiles-import-open",
            }],
            Outcome::Visible {
                anchor: "profile-import-modal",
            },
        ),
        (
            "delete",
            CaptureScenario::ProfilesDeleteConfirm,
            &[
                Step::Press {
                    target: "profiles-delete-open-profile-2",
                },
                Step::Press {
                    target: "profiles-delete-confirm-profile-2",
                },
            ],
            Outcome::Changed {
                anchor: "profiles-catalog-rows",
            },
        ),
        (
            "subscription error",
            CaptureScenario::ProfilesSubscriptionError,
            &[Step::Press {
                target: "profile-refresh",
            }],
            Outcome::Visible {
                anchor: "profile-refresh-result",
            },
        ),
        (
            "filter",
            CaptureScenario::ProfilesFilterEditor,
            &[
                Step::Press {
                    target: "profile-filter-open-profile-2",
                },
                Step::Type {
                    target: "profile-filter-include",
                    value: "example.com",
                },
            ],
            Outcome::Changed {
                anchor: "profile-filter-editor",
            },
        ),
        (
            "aggregator open",
            CaptureScenario::ProfilesAggregatorWizard,
            &[Step::Press {
                target: "profiles-aggregator-open",
            }],
            Outcome::Visible {
                anchor: "profiles-aggregator-wizard",
            },
        ),
        (
            "aggregator preview",
            CaptureScenario::ProfilesAggregatorPreview,
            &[
                Step::Press {
                    target: "profiles-aggregator-open",
                },
                Step::Type {
                    target: "aggregation-target",
                    value: "Capture Merge",
                },
                Step::Press {
                    target: "aggregation-preview-run",
                },
            ],
            Outcome::Changed {
                anchor: "aggregation-preview",
            },
        ),
        (
            "script sandbox",
            CaptureScenario::ProfilesScriptSandbox,
            &[
                Step::Press {
                    target: "editor-tab-script",
                },
                Step::Press {
                    target: "script-preset-streaming-groups",
                },
                Step::Press {
                    target: "script-sandbox-run",
                },
            ],
            Outcome::Changed {
                anchor: "script-workbench-report",
            },
        ),
        (
            "script export",
            CaptureScenario::ProfilesScriptExportReview,
            &[
                Step::Press {
                    target: "editor-tab-script",
                },
                Step::Press {
                    target: "script-preset-streaming-groups",
                },
                Step::Press {
                    target: "script-export-prepare",
                },
            ],
            Outcome::Changed {
                anchor: "script-workbench-report",
            },
        ),
        (
            "diff",
            CaptureScenario::ProfilesDiffViewer,
            &[
                Step::Press {
                    target: "editor-tab-history",
                },
                Step::Press {
                    target: "snapshot-diff-profile-1-snap-20261020",
                },
            ],
            Outcome::Visible {
                anchor: "snapshot-diff-panel",
            },
        ),
        (
            "restore",
            CaptureScenario::ProfilesSnapshotRestoreConfirm,
            &[
                Step::Press {
                    target: "editor-tab-history",
                },
                Step::Press {
                    target: "snapshot-restore-profile-1-snap-20261020",
                },
                Step::Press {
                    target: "snapshot-restore-confirm",
                },
            ],
            Outcome::Changed {
                anchor: "snapshot-restore-review",
            },
        ),
        (
            "large document",
            CaptureScenario::EditorLargeDocumentWindow,
            &[Step::Press {
                target: "editor-diagnostic-0",
            }],
            Outcome::Changed {
                anchor: "editor-buffer-panel",
            },
        ),
    ];
    for (label, scenario, steps, outcome) in cases {
        let plan = scenario.plan();
        assert_eq!(plan.steps, steps, "{label} steps");
        assert_eq!(plan.outcome, outcome, "{label} outcome");
    }
}

#[test]
fn batch_four_remaining_plans_use_real_controls() {
    let cases: [(&str, CaptureScenario, &[Step], Outcome); 18] = [
        (
            "lifecycle recovery",
            CaptureScenario::LifecycleRecoveryPanel,
            &[Step::Press {
                target: "doctor-bootstrap",
            }],
            Outcome::Changed {
                anchor: "doctor-viewport",
            },
        ),
        (
            "core version rollback",
            CaptureScenario::CoreVersionRollbackConfirm,
            &[
                Step::Press {
                    target: "runtime-rollback",
                },
                Step::Press {
                    target: "runtime-confirm",
                },
            ],
            Outcome::Changed {
                anchor: "runtime-viewport",
            },
        ),
        (
            "settings permission panel",
            CaptureScenario::SettingsPermissionPanel,
            &[Step::Press {
                target: "settings-permission-run",
            }],
            Outcome::Changed {
                anchor: "settings-permission-panel",
            },
        ),
        (
            "settings lan security",
            CaptureScenario::SettingsLanSecurity,
            &[Step::Press {
                target: "setting-lan_security_auth",
            }],
            Outcome::Changed {
                anchor: "setting-row-lan_security_auth",
            },
        ),
        (
            "overview reconnect mask",
            CaptureScenario::OverviewReconnectMask,
            &[Step::Press {
                target: "overview-lifecycle",
            }],
            Outcome::Changed {
                anchor: "overview-lifecycle-readout",
            },
        ),
        (
            "overview card reorder",
            CaptureScenario::OverviewCardReorder,
            &[Step::Press {
                target: "overview-card-up-metrics",
            }],
            Outcome::Changed {
                anchor: "overview-cards-band",
            },
        ),
        (
            "proxies group expanded",
            CaptureScenario::ProxiesGroupExpanded,
            &[Step::Press {
                target: "proxies-group-toggle-AUTO",
            }],
            Outcome::Changed {
                anchor: "proxies-rows",
            },
        ),
        (
            "proxies node detail drawer",
            CaptureScenario::ProxiesNodeDetailDrawer,
            &[Step::Press {
                target: "proxies-detail-toggle-AUTO-HK-01",
            }],
            Outcome::Changed {
                anchor: "proxies-rows",
            },
        ),
        (
            "speedtest progress cancel",
            CaptureScenario::SpeedtestProgressCancel,
            &[
                Step::Press {
                    target: "proxies-speedtest-start",
                },
                Step::Press {
                    target: "proxies-speedtest-cancel",
                },
            ],
            Outcome::Changed {
                anchor: "proxies-speedtest-phase",
            },
        ),
        (
            "rules tracer drawer",
            CaptureScenario::RulesTracerDrawer,
            &[
                Step::Press {
                    target: "rules-tab-tracer",
                },
                Step::Type {
                    target: "rules-tracer-query",
                    value: "github.com",
                },
                Step::Press {
                    target: "rules-tracer-run",
                },
            ],
            Outcome::Changed {
                anchor: "rules-tracer-panel",
            },
        ),
        (
            "rules override editor",
            CaptureScenario::RulesOverrideEditor,
            &[
                Step::Press {
                    target: "rules-tab-tracer",
                },
                Step::Type {
                    target: "rules-tracer-query",
                    value: "github.com",
                },
                Step::Press {
                    target: "rules-tracer-run",
                },
                Step::Press {
                    target: "rules-override-prepare",
                },
            ],
            Outcome::Changed {
                anchor: "rules-tracer-panel",
            },
        ),
        (
            "rules provider refresh error",
            CaptureScenario::RulesProviderRefreshError,
            &[
                Step::Press {
                    target: "rules-tab-providers",
                },
                Step::Press {
                    target: "rules-provider-refresh",
                },
                Step::Press {
                    target: "rules-provider-refresh-confirm",
                },
            ],
            Outcome::Changed {
                anchor: "rules-viewport",
            },
        ),
        (
            "dns leak alert",
            CaptureScenario::DnsLeakAlert,
            &[Step::Press {
                target: "dns-leak-probe",
            }],
            Outcome::Changed {
                anchor: "dns-viewport",
            },
        ),
        (
            "connections grouping",
            CaptureScenario::ConnectionsGrouping,
            &[Step::Press {
                target: "connections-grouping-by_host",
            }],
            Outcome::Changed {
                anchor: "connections-grouping-by_host",
            },
        ),
        (
            "runtime telemetry observation",
            CaptureScenario::RuntimeTelemetryObservation,
            &[Step::Press {
                target: "runtime-check",
            }],
            Outcome::Changed {
                anchor: "runtime-viewport",
            },
        ),
        (
            "sync restore confirm",
            CaptureScenario::SyncRestoreConfirm,
            &[
                Step::Press {
                    target: "snapshot-restore-profile-1-snap-20261020",
                },
                Step::Press {
                    target: "snapshot-restore-confirm",
                },
            ],
            Outcome::Changed {
                anchor: "snapshot-restore-review",
            },
        ),
        (
            "shell routing intent control",
            CaptureScenario::ShellRoutingIntentControl,
            &[
                Step::Press {
                    target: "routing-mode-global",
                },
                Step::Press {
                    target: "routing-confirm",
                },
            ],
            Outcome::Changed {
                anchor: "routing-current",
            },
        ),
        (
            "shell routing intent authentication",
            CaptureScenario::ShellRoutingIntentAuthentication,
            &[Step::Press {
                target: "routing-refresh",
            }],
            Outcome::Changed {
                anchor: "routing-current",
            },
        ),
    ];
    for (label, scenario, steps, outcome) in cases {
        let plan = scenario.plan();
        assert_eq!(plan.steps, steps, "{label} steps");
        assert_eq!(plan.outcome, outcome, "{label} outcome");
    }
}

#[test]
fn search_plans_anchor_result_regions_not_the_search_input() {
    for (scenario, anchor) in [
        (
            CaptureScenario::ConnectionsSearchHighlight,
            "connections-search-summary",
        ),
        (CaptureScenario::LogsSearchHighlight, "log-viewport"),
        (CaptureScenario::ProxiesSearchHighlight, "proxies-rows"),
        (CaptureScenario::RulesSearchHighlight, "rules-viewport"),
    ] {
        let plan = scenario.plan();
        assert_eq!(plan.outcome, Outcome::Changed { anchor });
        assert_eq!(plan.steps.len(), 1);
        assert!(matches!(plan.steps[0], Step::Type { .. }));
    }
}
