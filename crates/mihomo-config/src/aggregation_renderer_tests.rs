use super::*;
use infiltrator_contract::aggregator::AggregationDocumentFormat;
use infiltrator_domain::filter::{ContentDedupStrategy, NodeSortOrder};
use infiltrator_domain::profile_aggregator::ProfileAggregator;
use infiltrator_domain::profile_converter::{AggregationOptions, SourceSubscription};

fn sources() -> [SourceSubscription; 2] {
    [
        SourceSubscription::with_prefix(
            "Airport-A",
            r#"
proxies:
  - name: "🇭🇰 香港 01"
    type: ss
    server: 1.1.1.1
    port: 443
    password: pass
  - name: "🇯🇵 Tokyo 01"
    type: ss
    server: 2.2.2.2
    port: 443
    password: pass
"#,
            "AirportA",
        ),
        SourceSubscription::with_prefix(
            "Airport-B",
            r#"
proxies:
  - name: "🇭🇰 香港 01"
    type: ss
    server: 1.1.1.1
    port: 443
    password: pass
  - name: "🇺🇸 US West"
    type: trojan
    server: 3.3.3.3
    port: 443
    password: pass
"#,
            "AirportB",
        ),
    ]
}

fn options() -> AggregationOptions {
    AggregationOptions {
        content_dedup: ContentDedupStrategy::KeepFirst,
        normalize_country_code: true,
        remove_emojis: true,
        sort_by: NodeSortOrder::CountryCode,
        generate_proxy_groups: true,
        ..Default::default()
    }
}

#[test]
fn renderer_preserves_the_published_golden_bytes() {
    let plan = ProfileAggregator::plan(&sources(), &options()).expect("plan");
    let document = MihomoAggregationRenderer.render(&plan).expect("render");

    assert_eq!(document.format, AggregationDocumentFormat::MihomoYaml);
    assert_eq!(
        document.as_str(),
        include_str!("../tests/fixtures/aggregation_renderer_golden.yaml")
    );
    assert_eq!(
        document.as_str().as_bytes(),
        include_bytes!("../tests/fixtures/aggregation_renderer_golden.yaml")
    );
}

#[test]
fn renderer_omits_proxy_groups_when_the_plan_has_none() {
    let plan = ProfileAggregator::plan(
        &sources(),
        &AggregationOptions {
            generate_proxy_groups: false,
            ..options()
        },
    )
    .expect("plan");
    let document = MihomoAggregationRenderer.render(&plan).expect("render");
    assert!(!document.as_str().contains("proxy-groups:"));
    assert!(document.as_str().contains("rules:"));
}
