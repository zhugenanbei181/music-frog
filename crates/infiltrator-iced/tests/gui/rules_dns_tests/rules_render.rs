//! Behavior cases for rules render.
//! test-intent: behavior

use super::*;
use infiltrator_composition::capture_fixtures::list_document;

#[test]
fn test_rules_render_cache_and_filter() {
    let (mut state, _) = AppState::new();
    let _ = state.update(Message::RulesLoaded(Ok(list_document(vec![
        RuleDefinition {
            rule: "DOMAIN,example.com,DIRECT".into(),
            enabled: true,
        },
        RuleDefinition {
            rule: "IP-CIDR,10.0.0.0/8,REJECT".into(),
            enabled: true,
        },
        RuleDefinition {
            rule: "DOMAIN-SUFFIX,example.net,GLOBAL".into(),
            enabled: true,
        },
    ]))));

    assert_eq!(state.editor.rules_render_cache.len(), 3);
    assert_eq!(state.editor.rules_filtered_count(), 3);
    assert_eq!(state.editor.rules_render_cache[0].payload, "example.com");

    let _ = state.update(Message::FilterRules("example.net".into()));
    assert_eq!(state.editor.rules_page, 0);
    assert_eq!(state.editor.rules_filtered_count(), 1);
}
