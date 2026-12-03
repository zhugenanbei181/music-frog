//! Mihomo renderer for the structured multi-subscription aggregation plan.
//!
//! The domain plan contains only typed values. This adapter owns the Mihomo
//! document shape, including proxy-group health-check defaults and the final
//! `MATCH` rule.

use infiltrator_contract::aggregator::{AggregationDocument, AggregationGroupKind};
use infiltrator_domain::profile_aggregator::{AggregationPlan, MASTER_SELECT_GROUP};
use infiltrator_ports::aggregation_renderer::AggregationRendererPort;
use lurker_core_ports::error::PortError;
use serde_yaml_ng::{Mapping, Value};

/// Default health-check URL used by every generated `url-test` group.
const HEALTH_CHECK_URL: &str = "http://www.gstatic.com/generate_204";
/// Default `url-test` probe interval in seconds.
const HEALTH_CHECK_INTERVAL: u64 = 300;
/// Default `url-test` tolerance in milliseconds.
const HEALTH_CHECK_TOLERANCE: u64 = 50;

#[derive(Clone, Copy, Debug, Default)]
pub struct MihomoAggregationRenderer;

impl AggregationRendererPort for MihomoAggregationRenderer {
    fn render(&self, plan: &AggregationPlan) -> Result<AggregationDocument, PortError> {
        render_plan(plan).map(AggregationDocument::mihomo_yaml)
    }
}

fn render_plan(plan: &AggregationPlan) -> Result<String, PortError> {
    let mut doc = Mapping::new();
    doc.insert(Value::String("port".into()), Value::Number(7890.into()));
    doc.insert(
        Value::String("socks-port".into()),
        Value::Number(7891.into()),
    );
    doc.insert(Value::String("mode".into()), Value::String("rule".into()));
    doc.insert(
        Value::String("log-level".into()),
        Value::String("info".into()),
    );
    doc.insert(
        Value::String("proxies".into()),
        serde_yaml_ng::to_value(&plan.proxies).map_err(render_error)?,
    );

    if !plan.groups.is_empty() {
        let group_values: Vec<Value> = plan
            .groups
            .iter()
            .map(|group| {
                let mut entry = Mapping::new();
                entry.insert(
                    Value::String("name".into()),
                    Value::String(group.name.clone()),
                );
                entry.insert(
                    Value::String("type".into()),
                    Value::String(group.group_type.as_str().to_owned()),
                );
                if group.group_type == AggregationGroupKind::UrlTest {
                    entry.insert(
                        Value::String("url".into()),
                        Value::String(HEALTH_CHECK_URL.into()),
                    );
                    entry.insert(
                        Value::String("interval".into()),
                        Value::Number(HEALTH_CHECK_INTERVAL.into()),
                    );
                    entry.insert(
                        Value::String("tolerance".into()),
                        Value::Number(HEALTH_CHECK_TOLERANCE.into()),
                    );
                }
                entry.insert(
                    Value::String("proxies".into()),
                    serde_yaml_ng::to_value(&group.members).map_err(render_error)?,
                );
                Ok(Value::Mapping(entry))
            })
            .collect::<Result<Vec<_>, PortError>>()?;
        doc.insert(
            Value::String("proxy-groups".into()),
            Value::Sequence(group_values),
        );
    }

    doc.insert(
        Value::String("rules".into()),
        Value::Sequence(vec![Value::String(format!("MATCH,{MASTER_SELECT_GROUP}"))]),
    );

    serde_yaml_ng::to_string(&Value::Mapping(doc)).map_err(render_error)
}

fn render_error(error: serde_yaml_ng::Error) -> PortError {
    PortError::Failed(format!("Mihomo aggregation render failed: {error}"))
}

#[cfg(test)]
#[path = "aggregation_renderer_tests.rs"]
mod aggregation_renderer_tests;
