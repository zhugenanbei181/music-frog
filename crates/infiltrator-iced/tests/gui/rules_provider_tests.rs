use super::*;
use async_trait::async_trait;
use infiltrator_application::rule_provider_application::RuleProviderRuntimeAccess;
use infiltrator_composition::capture_fixtures::list_document;
use infiltrator_contract::provider_cache::{
    ProviderCachePurge, ProviderContentOrigin, RuleProviderCacheSnapshot,
};
use infiltrator_contract::rule_document::RuleDefinition;
use infiltrator_contract::rules_workspace::RulesJsonSection;
use infiltrator_iced::types::rules::{ProviderMaintenanceStage, ProviderUnpackState};
use infiltrator_ports::rule_provider_cache::{
    ProviderCacheEntry, ProviderFileFact, RuleProviderCachePort,
};
use infiltrator_presentation::rule_list_editor::RuleListReadback;
use lurker_core_ports::error::PortError;
use std::sync::Arc;

struct FakeCache {
    bytes: Option<Vec<u8>>,
}

#[async_trait]
impl RuleProviderCachePort for FakeCache {
    async fn read_provider(
        &self,
        _declaration: &RuleProviderDeclaration,
    ) -> Result<Option<ProviderCacheEntry>, PortError> {
        Ok(self.bytes.as_ref().map(|bytes| ProviderCacheEntry {
            origin: ProviderContentOrigin::KernelCacheFile,
            path: None,
            bytes: bytes.clone(),
        }))
    }

    async fn purge(&self) -> Result<ProviderCachePurge, PortError> {
        Ok(ProviderCachePurge {
            directory: Some("/kernel/rules".to_owned()),
            files_removed: 3,
            bytes_freed: 300,
        })
    }

    async fn fingerprint(
        &self,
        _declaration: &RuleProviderDeclaration,
    ) -> Result<Option<ProviderFileFact>, PortError> {
        Ok(None)
    }

    async fn snapshot(&self) -> Result<RuleProviderCacheSnapshot, PortError> {
        Ok(RuleProviderCacheSnapshot::ready("/kernel/rules", 0, 0))
    }
}

#[test]
fn declarations_come_from_the_loaded_profile_json_only() {
    let (mut state, _) = AppState::new();
    assert!(state.declared_rule_providers().is_empty());
    state
        .editor
        .rules_model
        .observe_json_document(RulesJsonSection::RuleProviders, "{}".to_owned());
    assert!(state.declared_rule_providers().is_empty());
    state.editor.rules_model.observe_json_document(
        RulesJsonSection::RuleProviders,
        r#"{"ads":{"type":"inline","behavior":"domain","payload":["ads.com"]}}"#.to_owned(),
    );
    let declarations = state.declared_rule_providers();
    assert_eq!(declarations.len(), 1);
    assert_eq!(declarations[0].name, "ads");
    assert!(declarations[0].is_inline());
}

#[test]
fn provider_maintenance_stage_makes_the_two_operations_mutually_exclusive() {
    let mut state = ProviderUnpackState::default();
    assert_eq!(state.stage, ProviderMaintenanceStage::Idle);
    assert!(!state.stage.is_busy());

    // A provider read starts the one stage the card can be in.
    assert_eq!(state.begin_unpack(), Ok(()));
    assert_eq!(state.stage, ProviderMaintenanceStage::Unpacking);
    assert!(state.stage.is_busy());

    // A cache purge requested while the read is in flight is refused with the
    // running stage. The old flag pair could hold both at once.
    assert_eq!(
        state.begin_cache_purge(),
        Err(ProviderMaintenanceStage::Unpacking)
    );
    assert_eq!(state.stage, ProviderMaintenanceStage::Unpacking);

    // The same holds in the other direction.
    let mut purging = ProviderUnpackState::default();
    assert_eq!(purging.begin_cache_purge(), Ok(()));
    assert_eq!(purging.stage, ProviderMaintenanceStage::PurgingCache);
    assert_eq!(
        purging.begin_unpack(),
        Err(ProviderMaintenanceStage::PurgingCache)
    );

    // Finishing returns the card to idle.
    state.finish();
    assert_eq!(state.stage, ProviderMaintenanceStage::Idle);
    assert_eq!(state.begin_cache_purge(), Ok(()));
}

#[test]
fn unpack_without_a_declaration_reports_an_honest_status() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::UnpackRuleProviderToCustom("absent".to_owned()));
    assert!(state.editor.rule_list.draft.is_empty());
    assert!(!state.editor.rule_list.dirty());
    assert_eq!(
        state.editor.provider_unpack.stage,
        ProviderMaintenanceStage::Idle
    );
    let status = state
        .editor
        .provider_unpack
        .status_message
        .clone()
        .expect("status");
    assert!(status.contains("absent"), "{status}");
}

#[test]
fn purge_without_a_port_reports_a_typed_error() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::PurgeRuleProviderCache);
    assert_eq!(
        state.editor.provider_unpack.stage,
        ProviderMaintenanceStage::Idle
    );
    let status = state
        .editor
        .provider_unpack
        .status_message
        .clone()
        .expect("status");
    assert!(status.contains("cache location"), "{status}");
}

#[tokio::test]
async fn unpack_reads_the_host_cache_through_the_injected_port() {
    let (mut state, _) = AppState::new();
    state.editor.rules_model.observe_json_document(
        RulesJsonSection::RuleProviders,
        r#"{"cn":{"type":"http","behavior":"domain","format":"text","url":"https://example.com/cn.txt"}}"#
            .to_owned(),
    );
    state.runtime.rule_provider_cache_port = Some(Arc::new(FakeCache {
        bytes: Some(b"cached.cn\n".to_vec()),
    }));
    state.editor.rule_list.draft = vec![RuleDefinition {
        rule: "MATCH,DIRECT".to_owned(),
        enabled: true,
    }];
    let document = list_document(state.editor.rule_list.draft.clone());
    state
        .editor
        .rule_list
        .observe_readback(RuleListReadback::Observed(document));
    // The shared application service is exactly what the handler drives;
    // the async result then lands in `finish_rule_provider_unpack`.
    let declaration = state.declared_rule_provider("cn").expect("declaration");
    let plan = RuleProviderApplication::new(state.runtime.rule_provider_cache_port.clone())
        .deconstruct(
            &declaration,
            "PROXY",
            RuleProviderRuntimeAccess::Unavailable,
        )
        .await
        .expect("plan");
    assert_eq!(plan.origin, ProviderContentOrigin::KernelCacheFile);
    assert_eq!(plan.entries[0].rule, "DOMAIN-SUFFIX,cached.cn,PROXY");

    let _ = state.finish_rule_provider_unpack(Ok(plan));
    assert_eq!(
        state.editor.rule_list.draft[0].rule,
        "DOMAIN-SUFFIX,cached.cn,PROXY"
    );
    assert_eq!(state.editor.rule_list.draft[1].rule, "MATCH,DIRECT");
    assert!(state.editor.rule_list.dirty());
    assert_eq!(state.editor.provider_unpack.unpacked_rules_count, 1);
    assert!(
        state
            .editor
            .provider_unpack
            .status_message
            .as_deref()
            .is_some_and(|status| status.contains("kernel-cache-file"))
    );
}
