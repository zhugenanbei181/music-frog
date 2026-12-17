//! test-intent: behavior
//! Drive the mounted Rules search and inspect the paragraph the surface lays out.

use infiltrator_contract::command::{CommandIntent, CommandResult};
use infiltrator_contract::rule_snapshot::RuleSnapshot;
use infiltrator_contract::surface::HostKind;
use infiltrator_contract::surface_snapshot::{RulesPageSnapshot, SurfaceSnapshot};
use infiltrator_nsh::{
    App, SURFACE,
    store::{NshHost, queue_host},
};
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::{CoreIdentity, CoreInstanceId, EngineId};
use lurker_core_contract::lifecycle::CoreLifecycle;
use lurker_core_contract::page::PageData;
use lurker_core_contract::session::SessionToken;
use lurker_core_ports::error::PortError;
use nsh_core::geometry::Size;
use nsh_core::platform::{Idiom, Os};
use nsh_core::prelude::px;
use nsh_core::{AttributedText, Hsla};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const SEARCH: &str = "id:rules-search";
const CLEAR: &str = "id:rules-search-clear";
const WAIT: Duration = Duration::from_secs(5);
const DECOY: &str = "DOMAIN-SUFFIX,CafeeeeRoute.invalid,DIRECT";
const OTHER: &str = "IP-CIDR,192.0.2.0/24,DIRECT";
const PREFIX: &str = "DOMAIN-KEYWORD,前置🧭-";
const MATCHED: &str = "DOMAIN-KEYWORD,前置🧭-CaFe+Route-cafe+route,FORWARD,no-resolve";

struct Owner {
    snapshot: SurfaceSnapshot,
    writes: AtomicUsize,
}

#[async_trait::async_trait]
impl NshHost for Owner {
    async fn read_snapshot(&self) -> Result<SurfaceSnapshot, PortError> {
        Ok(self.snapshot.clone())
    }

    async fn submit(&self, _: CommandIntent) -> Result<CommandResult, PortError> {
        self.writes.fetch_add(1, Ordering::Relaxed);
        Err(PortError::PermissionDenied(
            "fixture is read-only".to_owned(),
        ))
    }
}

fn owner() -> Arc<Owner> {
    let mut snapshot = SurfaceSnapshot::unavailable(
        SURFACE,
        HostKind::Desktop,
        Failure::unsupported("isolated Rules highlight fixture"),
    );
    snapshot.core.identity = Some(CoreIdentity::new(
        EngineId::mihomo(),
        CoreInstanceId::new("rules-highlight-fixture").unwrap(),
        None,
    ));
    snapshot.core.lifecycle = CoreLifecycle::Running;
    snapshot.core.session_token = Some(SessionToken::new(1));
    snapshot.pages.rules = PageData::ready(RulesPageSnapshot {
        document: None,
        total_rules: 3,
        default_action: "DIRECT".to_owned(),
        providers: Vec::new(),
        rules: [DECOY, OTHER, MATCHED]
            .into_iter()
            .enumerate()
            .map(|(id, expression)| RuleSnapshot {
                id,
                raw: expression.to_owned(),
                is_enabled: true,
                ..Default::default()
            })
            .collect(),
        tracer: Default::default(),
        mrs_acceleration: Default::default(),
        hit_audit: None,
        rule_publish_limit: 3,
        provider_cache: Default::default(),
        etag_support: Default::default(),
        json_documents: Vec::new(),
    });
    Arc::new(Owner {
        snapshot,
        writes: AtomicUsize::new(0),
    })
}

fn rendered_rule(app: &Headless) -> Arc<AttributedText> {
    app.screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden && node.bounds.size.width.0 > 0.0)
        .filter_map(|node| node.text)
        .find_map(|text| (text.text.text == MATCHED).then_some(text.text))
        .expect("the full original expression must be mounted as one paragraph")
}

fn assert_unstyled(app: &Headless) {
    let text = rendered_rule(app);
    assert!(!text.spans.is_empty());
    assert!(
        text.spans
            .iter()
            .all(|span| !span.style.decoration.underline && span.style.background.is_none()),
        "an empty query must not decorate the rule"
    );
}

#[test]
fn mounted_rules_search_underlines_exact_original_literal_matches() {
    let owner = owner();
    queue_host(owner.clone());
    let mut config = EngineConfig::new(Root::of::<App>());
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    app.set_viewport(Size {
        width: px(1180.0),
        height: px(780.0),
    })
    .unwrap();
    app.wait_for("id:shell-side-rules").unwrap();
    app.press("id:shell-side-rules").unwrap();
    app.wait_for(SEARCH).unwrap();
    app.wait_for(DECOY).unwrap();
    app.wait_for(OTHER).unwrap();
    app.wait_for(MATCHED).unwrap();
    assert_unstyled(&app);

    // '+' is literal, not a regex quantifier: CafeeeeRoute must disappear.
    app.type_text(SEARCH, "  caFe+RoUtE  ").unwrap();
    app.wait_for_gone(DECOY, WAIT).unwrap();
    app.wait_for_gone(OTHER, WAIT).unwrap();
    app.wait_for(MATCHED).unwrap();
    app.wait_for("id:rules-toggle-2").unwrap();
    app.wait_for_gone("id:rules-toggle-0", WAIT).unwrap();
    assert_eq!(owner.writes.load(Ordering::Relaxed), 0);

    let displayed = rendered_rule(&app);
    let units: Vec<_> = displayed.text.encode_utf16().collect();
    let marked: Vec<_> = displayed
        .spans
        .iter()
        .filter(|span| span.style.decoration.underline)
        .map(|span| {
            let range = span.start as usize..span.end as usize;
            (range.clone(), String::from_utf16(&units[range]).unwrap())
        })
        .collect();
    let first = PREFIX.encode_utf16().count();
    let second = first + "CaFe+Route-".len();
    assert_eq!(
        marked,
        [
            (first..first + "CaFe+Route".len(), "CaFe+Route".to_owned()),
            (second..second + "cafe+route".len(), "cafe+route".to_owned()),
        ],
        "the visible rule must carry both exact underlined spans at original UTF-16 offsets"
    );
    assert!(
        displayed
            .spans
            .iter()
            .any(|span| span.style.background.is_none())
    );
    for span in displayed
        .spans
        .iter()
        .filter(|span| span.style.decoration.underline)
    {
        let background = span
            .style
            .background
            .expect("the match uses a paired theme fill");
        let ratio = Hsla::from(span.style.color).contrast_ratio(Hsla::from(background.color));
        assert!(
            ratio >= 4.5,
            "highlight text {:?} on {:?} has only {ratio:.2}:1 contrast",
            span.style.color,
            background.color
        );
    }
    assert!(
        displayed
            .spans
            .iter()
            .all(|span| { span.style.decoration.underline == span.style.background.is_some() })
    );

    app.press(CLEAR).unwrap();
    app.wait_for(DECOY).unwrap();
    app.wait_for(OTHER).unwrap();
    app.wait_for(MATCHED).unwrap();
    assert_unstyled(&app);

    app.type_text(SEARCH, "missing+[x]").unwrap();
    app.wait_for_gone(MATCHED, WAIT).unwrap();
    app.wait_for("没有匹配到规则： missing+[x]").unwrap();
    assert_eq!(owner.writes.load(Ordering::Relaxed), 0);
}
