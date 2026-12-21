use super::rows::Row;
use super::tracer::{override_target_value, trace_result};
use super::*;
use infiltrator_contract::command::CommandResult;
use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::surface::{HostKind, SurfaceKind};
use infiltrator_contract::surface_snapshot::RulesPageSnapshot;
use lurker_core_contract::error::{ErrorCode, Failure};
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::page::PageData;
use lurker_core_ports::error::PortError;

fn fixture_snapshot() -> SurfaceSnapshot {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SurfaceKind::NshDesktop,
        HostKind::Desktop,
        Failure::unsupported("test host"),
    );
    snapshot.pages.rules = PageData {
        status: PageStatus::Ready,
        data: Some(RulesPageSnapshot {
            document: None,
            total_rules: 42,
            default_action: "FINAL".to_owned(),
            providers: vec![RuleProviderSnapshot {
                name: "cn".to_owned(),
                provider_type: String::new(),
                rule_count: 7,
                behavior: "domain".to_owned(),
                vehicle_type: String::new(),
                updated_at: String::new(),
                controller: None,
                source_url: None,
                refresh_interval_secs: None,
                cache_fingerprint: None,
            }],
            rules: vec![
                RuleSnapshot {
                    rule_type: "DOMAIN-SUFFIX".to_owned(),
                    payload: "example.com".to_owned(),
                    proxy: "DIRECT".to_owned(),
                    hit_count: Some(3),
                    is_enabled: true,
                    ..Default::default()
                },
                RuleSnapshot {
                    rule_type: "IP-CIDR".to_owned(),
                    payload: "10.0.0.0/8".to_owned(),
                    proxy: "PROXY".to_owned(),
                    is_enabled: false,
                    ..Default::default()
                },
            ],
            tracer: Default::default(),
            mrs_acceleration: Default::default(),
            hit_audit: None,
            rule_publish_limit: 0,
            provider_cache: Default::default(),
            etag_support: Default::default(),
            json_documents: Vec::new(),
        }),
    };
    snapshot
}

#[test]
fn rows_carry_rules_hits_disabled_and_providers() {
    let snapshot = fixture_snapshot();
    let rows = rule_rows_for("zh-CN", Some(&snapshot), "", &RuleListEditor::default());
    assert_eq!(rows.len(), 2);
    match &rows[0] {
        Row::Rule { label, detail, .. } => {
            assert!(label.contains("DOMAIN-SUFFIX,example.com"), "{label}");
            assert!(detail.contains('3'), "{detail}");
        }
        other => panic!("first row must be the first rule: {other:?}"),
    }
    match &rows[1] {
        Row::Rule { label, detail, .. } => {
            assert!(label.contains("10.0.0.0/8"), "{label}");
            assert!(!detail.is_empty(), "disabled fact must be shown");
        }
        other => panic!("second row must be the disabled rule: {other:?}"),
    }
    let providers = provider_rows_for("zh-CN", Some(&snapshot));
    match &providers[1] {
        Row::Provider {
            label,
            detail,
            target,
        } => {
            assert_eq!(label, "cn");
            assert_eq!(detail, "7");
            assert_eq!(*target, None, "no published controller, no refresh");
        }
        other => panic!("last row must be the provider: {other:?}"),
    }
    let line = summary_line("zh-CN", Some(&snapshot));
    assert!(line.contains("42"), "{line}");
    assert!(line.contains("FINAL"), "{line}");
}

#[test]
fn rule_rows_carry_index_enabled_and_move_bounds() {
    let snapshot = fixture_snapshot();
    let rows = rule_rows_for("zh-CN", Some(&snapshot), "", &RuleListEditor::default());
    match &rows[0] {
        Row::Rule {
            index,
            enabled,
            can_move_up,
            can_move_down,
            ..
        } => {
            assert_eq!(*index, 0);
            assert!(*enabled);
            assert!(!*can_move_up, "the first rule has nowhere to move up");
            assert!(*can_move_down);
        }
        other => panic!("first row must be the first rule: {other:?}"),
    }
    match &rows[1] {
        Row::Rule {
            index,
            enabled,
            can_move_up,
            can_move_down,
            ..
        } => {
            assert_eq!(*index, 1);
            assert!(!*enabled);
            assert!(*can_move_up);
            assert!(!*can_move_down, "the last rule has nowhere to move down");
        }
        other => panic!("second row must be the second rule: {other:?}"),
    }
}

#[test]
fn toggle_and_move_intents_carry_the_row_index() {
    match toggle_intent(3) {
        CommandIntent::ToggleRuleEnabled { index } => assert_eq!(index, 3),
        other => panic!("expected a toggle intent: {other:?}"),
    }
    match move_intent(2, RuleMoveDirection::Up) {
        CommandIntent::MoveRule { index, direction } => {
            assert_eq!(index, 2);
            assert_eq!(direction, RuleMoveDirection::Up);
        }
        other => panic!("expected a move intent: {other:?}"),
    }
    match move_intent(2, RuleMoveDirection::Down) {
        CommandIntent::MoveRule { index, direction } => {
            assert_eq!(index, 2);
            assert_eq!(direction, RuleMoveDirection::Down);
        }
        other => panic!("expected a move intent: {other:?}"),
    }
}

#[test]
fn provider_rows_carry_the_published_controller_reference() {
    let expected = RuleProviderControllerReference {
        id: RuleProviderId::new(EngineId::new("mihomo").unwrap(), "cn").unwrap(),
        inventory_revision: RuleProviderRevision::new(7).unwrap(),
    };
    let mut snapshot = fixture_snapshot();
    if let Some(provider) = snapshot
        .pages
        .rules
        .data
        .as_mut()
        .map(|data| &mut data.providers[0])
    {
        provider.controller = Some(expected.clone());
    }
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-provider-row-fixture").unwrap(),
        None,
    ));
    let scope = snapshot.core.scope().unwrap();
    let rows = provider_rows_for("zh-CN", Some(&snapshot));
    match &rows[1] {
        Row::Provider { target, .. } => {
            let projected = providers::Provider::rendered(
                &scope,
                &snapshot.pages.rules.data.as_ref().unwrap().providers[0],
            );
            assert!(projected.is_some());
            assert_eq!(*target, projected, "the row fences its refresh");
        }
        other => panic!("last row must be the provider: {other:?}"),
    }
}

#[test]
fn provider_intents_carry_references_and_names() {
    match refresh_all_intent() {
        CommandIntent::RefreshRuleProviders => {}
        other => panic!("expected a refresh-all intent: {other:?}"),
    }
    match purge_cache_intent() {
        CommandIntent::PurgeRuleProviderCache => {}
        other => panic!("expected a purge-cache intent: {other:?}"),
    }
    let reference = RuleProviderControllerReference {
        id: RuleProviderId::new(EngineId::new("mihomo").unwrap(), "cn").unwrap(),
        inventory_revision: RuleProviderRevision::new(7).unwrap(),
    };
    match refresh_one_intent(reference.clone()) {
        CommandIntent::RefreshRuleProvider { reference: carried } => {
            assert_eq!(carried, reference)
        }
        other => panic!("expected a refresh-one intent: {other:?}"),
    }
    match unpack_intent("cn") {
        CommandIntent::UnpackRuleProvider { provider_name } => {
            assert_eq!(provider_name, "cn")
        }
        other => panic!("expected an unpack intent: {other:?}"),
    }
}

#[test]
fn without_a_snapshot_the_page_is_honestly_empty() {
    assert!(rule_rows_for("zh-CN", None, "", &RuleListEditor::default()).is_empty());
    assert!(provider_rows_for("zh-CN", None).is_empty());
    assert_eq!(
        summary_line("zh-CN", None),
        Lang("zh-CN").text("shell_readout_unknown")
    );
}

fn snapshot_with_document() -> SurfaceSnapshot {
    use infiltrator_contract::rule_document::RuleDocumentSnapshot;
    use infiltrator_contract::rule_source::RuleSourceIdentity;
    use std::collections::BTreeMap;
    let mut snapshot = fixture_snapshot();
    if let Some(data) = snapshot.pages.rules.data.as_mut() {
        data.document = Some(RuleDocumentSnapshot {
            source: RuleSourceIdentity {
                profile: "main".to_owned(),
                document_hash: "h1".to_owned(),
            },
            rules: Vec::new(),
            sub_rules: BTreeMap::new(),
            targets: Vec::new(),
        });
    }
    snapshot
}

#[test]
fn reset_hits_intent_fences_the_published_document_source() {
    assert_eq!(
        reset_hits_intent(&fixture_snapshot()),
        None,
        "no published document, no guessed fence"
    );
    match reset_hits_intent(&snapshot_with_document()).unwrap() {
        CommandIntent::ResetRuleHitCounters { expected_source } => {
            assert_eq!(expected_source.profile, "main");
            assert_eq!(expected_source.document_hash, "h1");
        }
        other => panic!("expected a hit-reset intent: {other:?}"),
    }
}

#[test]
fn add_rule_intent_trims_and_requires_every_field() {
    match add_rule_intent(" DOMAIN-SUFFIX ", " example.com ", " DIRECT ").unwrap() {
        CommandIntent::AddCustomRule {
            rule_type,
            payload,
            target,
        } => {
            assert_eq!(rule_type, "DOMAIN-SUFFIX");
            assert_eq!(payload, "example.com");
            assert_eq!(target, "DIRECT");
        }
        other => panic!("expected an add-rule intent: {other:?}"),
    }
    assert_eq!(add_rule_intent("DOMAIN", "", "DIRECT"), None);
    assert_eq!(add_rule_intent("DOMAIN", "example.com", "  "), None);
    assert_eq!(add_rule_intent("", "example.com", "DIRECT"), None);
}

#[test]
fn game_presets_intent_trims_target_and_rejects_empty() {
    match game_presets_intent(" DIRECT ").unwrap() {
        CommandIntent::ApplyGameRoutingPresets { target } => {
            assert_eq!(target, "DIRECT");
        }
        other => panic!("expected a game-presets intent: {other:?}"),
    }
    assert_eq!(game_presets_intent("   "), None);
    assert_eq!(game_presets_intent(""), None);
}

#[test]
fn trace_result_folds_accepted_rejected_and_failed_dispatches() {
    use infiltrator_contract::command::RequestId;
    assert!(
        trace_result(Ok(CommandResult::Accepted {
            request_id: RequestId::new(19),
        }))
        .is_ok(),
        "any produced/accepted completion is a successful finish"
    );
    let rejected = Failure::new(ErrorCode::InvalidInput, "bad query".to_owned(), false);
    let folded = trace_result(Err(PortError::Rejected(rejected))).unwrap_err();
    assert_eq!(folded.code, ErrorCode::InvalidInput);
    assert_eq!(folded.message, "bad query");
    assert!(
        trace_result(Err(PortError::Failed("host gone".to_owned()))).is_err(),
        "other host failures fold into an is_err failure"
    );
}

#[test]
fn override_target_value_prefers_the_trimmed_draft_then_the_suggestion() {
    assert_eq!(
        override_target_value(" PROXY ", Some("DIRECT")),
        Some("PROXY".to_owned()),
        "a typed target wins over the suggestion"
    );
    assert_eq!(
        override_target_value("   ", Some(" DIRECT ")),
        Some("DIRECT".to_owned()),
        "an empty draft falls back to the trimmed suggestion"
    );
    assert_eq!(override_target_value("", None), None);
    assert_eq!(override_target_value("  ", Some("  ")), None);
}

#[test]
fn picker_requires_fresh_document_targets_and_never_synthesizes_defaults() {
    let mut s = snapshot_with_document();
    assert!(target_choices(None).is_empty());
    assert!(target_choices(Some(&fixture_snapshot())).is_empty());
    assert!(target_choices(Some(&s)).is_empty());
    s.pages
        .rules
        .data
        .as_mut()
        .unwrap()
        .document
        .as_mut()
        .unwrap()
        .targets = vec!["z".into(), " ".into(), "z".into(), "a".into()];
    let choices = target_choices(Some(&s));
    assert_eq!(
        choices
            .iter()
            .map(|c| c.target.as_str())
            .collect::<Vec<_>>(),
        vec!["z", "a"]
    );
    let picked = &choices[0];
    assert_eq!(checked_target(&choices, None), None);
    assert_eq!(checked_target(&choices, Some(picked)), Some("z"));
    assert_eq!(
        checked_target(
            &choices,
            Some(&RuleChoice {
                source: picked.source.clone(),
                target: "other".into()
            })
        ),
        None
    );
    s.pages
        .rules
        .data
        .as_mut()
        .unwrap()
        .document
        .as_mut()
        .unwrap()
        .source
        .document_hash = "h2".to_owned();
    assert!(checked_target(&target_choices(Some(&s)), Some(picked)).is_none());
    s.pages.rules.status = PageStatus::Loading;
    assert!(target_choices(Some(&s)).is_empty());
}
