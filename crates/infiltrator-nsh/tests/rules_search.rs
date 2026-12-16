//! test-intent: behavior
//! The route's shared search and section switching over an in-memory owner.

use infiltrator_contract::command::{CommandIntent, CommandResult, RequestId};
use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::store::{NshHost, queue_host};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, CoreScope, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
const SEARCH: &str = "id:rules-search";
const CLEAR: &str = "id:rules-search-clear";
const LIST: &str = "id:rules-tab-list";
const PROVIDERS: &str = "id:rules-tab-providers";
const TARGET_ROW: &str = "id:rules-toggle-2";
const PROVIDER_NAME: &str = "Published external fixture";
const DOMAIN: &str = "DOMAIN-SUFFIX,alpha.invalid,DIRECT";
const RANGE: &str = "IP-CIDR,192.0.2.0/24,BLOCK";
const GROUPED: &str = "RULE-SET,fixture-network,FORWARD,no-resolve";

struct RulesOwner {
    snapshot: Mutex<SurfaceSnapshot>,
    submitted: Mutex<Vec<(Option<CoreScope>, usize)>>,
}

#[async_trait::async_trait]
impl NshHost for RulesOwner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.lock().unwrap().clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        panic!("rule edit bypassed its rendered scope");
    }

    async fn submit_rendered(
        &self,
        scope: Option<CoreScope>,
        intent: CommandIntent,
    ) -> Result<CommandResult, PortError> {
        let CommandIntent::ToggleRuleEnabled { index } = intent else {
            panic!("display-only rules controls submitted {intent:?}");
        };
        let mut s = self.snapshot.lock().unwrap();
        assert_eq!(scope, s.core.scope());
        self.submitted.lock().unwrap().push((scope, index));
        let row = &mut s.pages.rules.data.as_mut().unwrap().rules[index];
        row.is_enabled = !row.is_enabled;
        s.revision += 1;
        Ok(CommandResult::Completed {
            request_id: RequestId::new(s.revision),
        })
    }
}

fn rule(id: usize, raw: &str, kind: &str, payload: &str, proxy: &str) -> RuleSnapshot {
    RuleSnapshot {
        id,
        raw: raw.into(),
        rule_type: kind.into(),
        payload: payload.into(),
        proxy: proxy.into(),
        is_enabled: true,
        ..Default::default()
    }
}

fn fixture() -> (Arc<RulesOwner>, CoreScope) {
    let mut s = SurfaceSnapshot::unavailable(
        infiltrator_nsh::SURFACE,
        HostKind::Desktop,
        Failure::unsupported("in-memory rules fixture"),
    );
    s.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-search-fixture").unwrap(),
        None,
    ));
    s.core.lifecycle = CoreLifecycle::Running;
    s.core.session_token = Some(SessionToken::new(61));
    let scope = s.core.scope().unwrap();
    s.pages.rules = PageData::ready(RulesPageSnapshot {
        document: None,
        total_rules: 18,
        default_action: "DIRECT".into(),
        providers: vec![RuleProviderSnapshot {
            name: PROVIDER_NAME.into(),
            provider_type: "Rule".into(),
            rule_count: 3,
            behavior: "domain".into(),
            vehicle_type: "File".into(),
            updated_at: "read from the synthetic owner".into(),
            controller: None,
            source_url: None,
            refresh_interval_secs: None,
            cache_fingerprint: None,
        }],
        rules: vec![
            rule(1, DOMAIN, "DOMAIN-SUFFIX", "alpha.invalid", "DIRECT"),
            rule(2, RANGE, "IP-CIDR", "192.0.2.0/24", "BLOCK"),
            rule(3, GROUPED, "RULE-SET", "fixture-network", "FORWARD"),
        ],
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 3,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    });
    let owner = RulesOwner {
        snapshot: Mutex::new(s),
        submitted: Mutex::new(Vec::new()),
    };
    (Arc::new(owner), scope)
}

#[test]
fn mounted_rules_search_preserves_original_order_index_and_query_across_sections() {
    let (owner, scope) = fixture();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<infiltrator_nsh::App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.set_viewport(Size {
        width: px(1120.),
        height: px(860.),
    })
    .unwrap();
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for(SEARCH).unwrap();
    app.wait_for("按匹配表达式/类型/目标即时搜索规则").unwrap();
    assert!(app.screen().layout_nodes().iter().any(|node| {
        node.test_id.as_deref() == Some("rules-search-label")
            && !node.hidden
            && node.bounds.size.width.0 > 0.0
    }));
    assert_eq!(
        app.screen()
            .accessibility(Some(SEARCH))
            .unwrap()
            .unwrap()
            .name,
        "按匹配表达式/类型/目标即时搜索规则",
    );
    app.wait_for(DOMAIN).unwrap();
    app.wait_for(RANGE).unwrap();
    app.wait_for(GROUPED).unwrap();
    app.wait_for("共享数据 owner 只发布了有界窗口：18 条运行规则中当前显示 3 条。")
        .unwrap();
    assert!(app.screen().selected(LIST).unwrap());
    assert!(!app.screen().shows(PROVIDER_NAME));

    app.type_text(SEARCH, " No-ReSoLvE ").unwrap();
    app.wait_for_gone(DOMAIN, WAIT).unwrap();
    app.wait_for_gone(RANGE, WAIT).unwrap();
    app.wait_for(GROUPED).unwrap();
    assert!(owner.submitted.lock().unwrap().is_empty());
    assert!(app.screen().selected(TARGET_ROW).unwrap());
    app.press(TARGET_ROW).unwrap();
    app.wait_until(
        "the original rule's owner readback disables it",
        WAIT,
        |screen| screen.selected(TARGET_ROW).ok() == Some(false),
    )
    .unwrap();
    assert_eq!(*owner.submitted.lock().unwrap(), [(Some(scope), 2)]);

    app.press(PROVIDERS).unwrap();
    app.wait_for(PROVIDER_NAME).unwrap();
    app.wait_for_gone(SEARCH, WAIT).unwrap();
    assert!(app.screen().selected(PROVIDERS).unwrap());
    assert!(!app.screen().shows(GROUPED));
    assert!(
        app.screen()
            .press_target("id:rules-provider-refresh")
            .unwrap()
            .is_none(),
        "a declaration without a controller is not refreshable",
    );

    app.press(LIST).unwrap();
    app.wait_for(GROUPED).unwrap();
    app.wait_for_gone(PROVIDER_NAME, WAIT).unwrap();
    assert!(!app.screen().shows(DOMAIN));
    assert!(!app.screen().shows(RANGE));
    assert!(!app.screen().selected(TARGET_ROW).unwrap());

    app.press(CLEAR).unwrap();
    app.wait_for(DOMAIN).unwrap();
    app.wait_for(RANGE).unwrap();
    // Type via the real keyboard route, without re-focusing the field by
    // selector. Clear has to hand focus back before this keystroke.
    app.press_key("z").unwrap();
    app.wait_for("没有匹配到规则： z").unwrap();
    app.wait_for_gone(TARGET_ROW, WAIT).unwrap();
    app.press(CLEAR).unwrap();
    app.wait_for(DOMAIN).unwrap();
    app.wait_for(RANGE).unwrap();
    app.wait_for(GROUPED).unwrap();

    let nodes = app.screen().layout_nodes();
    let rule_y = |index| {
        let id = format!("rules-toggle-{index}");
        nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some(id.as_str()))
            .unwrap()
            .bounds
            .origin
            .y
            .0
    };
    assert!(rule_y(0) < rule_y(1) && rule_y(1) < rule_y(2));
    assert_eq!(owner.submitted.lock().unwrap().len(), 1);
}
