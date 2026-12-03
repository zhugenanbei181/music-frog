//! Engine-owned renderer seam for a structured aggregation plan.
//!
//! The domain owns cleaning, clustering and topology synthesis. It never
//! serializes a profile. A renderer adapter receives the complete structured
//! plan and returns an explicitly formatted document for the application and
//! surfaces to consume.

use infiltrator_contract::aggregator::AggregationDocument;
use infiltrator_domain::profile_aggregator::AggregationPlan;
use lurker_core_contract::capability::Capability;
use lurker_core_ports::error::PortError;

/// Pure document renderer for one engine's aggregation profile format.
pub trait AggregationRendererPort: Send + Sync {
    fn render(&self, plan: &AggregationPlan) -> Result<AggregationDocument, PortError>;
}

/// Fail-closed renderer for a composition that has no engine adapter.
pub struct UnavailableAggregationRenderer {
    reason: String,
}

impl UnavailableAggregationRenderer {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

impl AggregationRendererPort for UnavailableAggregationRenderer {
    fn render(&self, _plan: &AggregationPlan) -> Result<AggregationDocument, PortError> {
        Err(PortError::unsupported(
            Capability::Profiles,
            self.reason.clone(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::aggregator::{AggregationDocumentFormat, AggregationGroupKind};
    use infiltrator_domain::profile_aggregator::{AggregationPlan, GeneratedGroup};

    struct FakeRenderer;

    impl AggregationRendererPort for FakeRenderer {
        fn render(&self, plan: &AggregationPlan) -> Result<AggregationDocument, PortError> {
            Ok(AggregationDocument::mihomo_yaml(format!(
                "groups: {}\n",
                plan.groups.len()
            )))
        }
    }

    #[test]
    fn renderer_receives_the_complete_structured_plan() {
        let plan = AggregationPlan {
            groups: vec![GeneratedGroup {
                name: "master".into(),
                group_type: AggregationGroupKind::Select,
                is_master: true,
                is_custom: false,
                members: Vec::new(),
            }],
            ..AggregationPlan::default()
        };
        let document = FakeRenderer.render(&plan).expect("render");
        assert_eq!(document.format, AggregationDocumentFormat::MihomoYaml);
        assert_eq!(document.as_str(), "groups: 1\n");
    }

    #[test]
    fn unavailable_renderer_fails_closed() {
        let failure = UnavailableAggregationRenderer::new("no renderer")
            .render(&AggregationPlan::default())
            .expect_err("unsupported");
        assert!(failure.to_string().contains("no renderer"));
    }
}
