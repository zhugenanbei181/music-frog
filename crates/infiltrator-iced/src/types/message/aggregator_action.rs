//! Typed actions of the multi-profile aggregation modal.
//!
//! The wizard edits one shared draft, asks the profile-aggregation owner for a
//! preview, and persists templates through that same owner. These actions stay
//! in one sibling enum so the application message bus carries a single typed
//! handoff instead of a second copy of the family.

use infiltrator_contract::aggregator::{
    AggregatedProfileOutcome, AggregationReport, AggregationTemplate,
};
use lurker_core_contract::error::InfiltratorError;

/// One action from the multi-profile aggregation wizard.
#[derive(Clone, Debug)]
pub enum AggregatorAction {
    /// Open the wizard and load its persisted template library.
    Open,
    /// Close the wizard without changing any profile.
    Close,
    /// Include or exclude one source profile.
    ToggleProfileSelection(String),
    /// Edit the new profile's target name.
    UpdateName(String),
    /// Toggle duplicate-member removal in the shared draft.
    ToggleDeduplicate,
    /// Toggle ISO-region grouping in the shared draft.
    ToggleGeoCluster,
    /// Toggle synthesized policy groups in the shared draft.
    ToggleGenerateGroups,
    /// Toggle emoji removal from generated names.
    ToggleRemoveEmojis,
    /// Ask the shared owner for a preview of the current draft.
    Preview,
    /// The owner published the preview report.
    PreviewFinished(Result<AggregationReport, InfiltratorError>),
    /// Persist the preview as a new independent profile.
    Create,
    /// The owner published the created profile outcome.
    Created(Result<AggregatedProfileOutcome, InfiltratorError>),
    /// Toggle the required-field precheck filter.
    ToggleAvailabilityPrecheck,
    /// Toggle activation after the generated profile is saved.
    ToggleActivateAfterCreate,
    /// Replace the regex rename rules.
    UpdateRenames(String),
    /// Edit a custom group's name draft.
    UpdateCustomGroupName(String),
    /// Edit a custom group's member keywords draft.
    UpdateCustomGroupKeywords(String),
    /// Append the custom group draft to the shared draft.
    AddCustomGroup,
    /// Remove one custom group by position.
    RemoveCustomGroup(usize),
    /// Load the persisted template library.
    LoadTemplates,
    /// The owner published the template library.
    TemplatesLoaded(Result<Vec<AggregationTemplate>, InfiltratorError>),
    /// Prefill the wizard from one saved template.
    ApplyTemplate(String),
    /// Persist the current draft as a template.
    SaveTemplate,
    /// Edit the template name draft.
    UpdateTemplateName(String),
    /// The owner published the saved template name.
    TemplateSaved(Result<String, InfiltratorError>),
    /// Delete one saved template.
    DeleteTemplate(String),
    /// The owner reported whether the requested template existed.
    TemplateDeleted(Result<(String, bool), InfiltratorError>),
    /// Re-read sources and refresh a previously generated profile.
    ReAggregate(String),
    /// The owner published the refreshed profile outcome.
    Reaggregated(Result<AggregatedProfileOutcome, InfiltratorError>),
}
