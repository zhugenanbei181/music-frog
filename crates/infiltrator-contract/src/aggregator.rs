//! DUAL-08 shared contract for the multi-subscription aggregator.
//!
//! The domain owns the cleaning/clustering/group-synthesis algorithm
//! (`infiltrator_domain::profile_aggregator`); this module is the language
//! neutral, serializable read model shared by the application, the surface
//! reader, and both UI surfaces. No surface re-implements clustering or
//! group synthesis.

use lurker_core_contract::lifecycle::CoreInactiveLifecycle;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::ops::Deref;
use std::str::Lines;

/// DUAL-08-08: one user-authored regular-expression rename rule applied to
/// node names during aggregation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationRenameRule {
    /// Regular expression matched against the node name.
    pub pattern: String,
    /// Replacement text (supports capture groups).
    pub replacement: String,
}

impl AggregationRenameRule {
    /// Parse the shared free-text syntax used by both surfaces: one
    /// `pattern => replacement` rule per line or per `;`. Returns the typed
    /// rules, or the offending line as a validation message so surfaces can
    /// point at the exact rule that failed.
    pub fn parse_list(text: &str) -> Result<Vec<Self>, String> {
        let mut rules = Vec::new();
        for line in text.split(['\n', ';']) {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((pattern, replacement)) = line.split_once("=>") else {
                return Err(line.to_string());
            };
            let pattern = pattern.trim();
            if pattern.is_empty() {
                return Err(line.to_string());
            }
            rules.push(Self {
                pattern: pattern.to_string(),
                replacement: replacement.trim().to_string(),
            });
        }
        Ok(rules)
    }

    /// Render rules back into the shared free-text syntax (one per line).
    pub fn to_text(rules: &[Self]) -> String {
        rules
            .iter()
            .map(|rule| format!("{} => {}", rule.pattern, rule.replacement))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// DUAL-08-10: one user-authored proxy group appended to the synthesized
/// topology. Members are selected by node-name keywords; no keywords selects
/// every surviving node.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationCustomGroup {
    /// Group name written into the profile.
    pub name: String,
    /// Typed proxy-group strategy. The contract keeps unknown wire values as
    /// `Other` so a persisted draft cannot be silently retyped; aggregation
    /// rejects them before rendering.
    pub group_type: AggregationGroupKind,
    /// Case-insensitive node-name keywords selecting the members.
    pub member_keywords: Vec<String>,
}

/// The proxy-group strategy understood by the aggregation pipeline.
///
/// `Other` is an explicit forward-compatibility state for a persisted or
/// external value this version does not understand. It is never synthesized
/// and the domain rejects it for user-authored groups.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum AggregationGroupKind {
    #[default]
    Select,
    UrlTest,
    Other(String),
}

impl AggregationGroupKind {
    /// The exact Mihomo group type token.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Select => "select",
            Self::UrlTest => "url-test",
            Self::Other(raw) => raw,
        }
    }

    /// Whether this is one of the two strategies the aggregator can emit for
    /// a user-authored group.
    pub const fn is_supported_custom(&self) -> bool {
        matches!(self, Self::Select | Self::UrlTest)
    }

    /// Copy the typed kind. Kept explicit because the presentation projection
    /// still reads the legacy text field through [`Self::clone`] below.
    pub fn clone_kind(&self) -> Self {
        Clone::clone(self)
    }

    /// Projection compatibility: the shared preview text expects the wire
    /// token as an owned string. Business logic must use [`Self::clone_kind`].
    #[allow(clippy::should_implement_trait)]
    pub fn clone(&self) -> String {
        self.as_str().to_owned()
    }
}

impl From<&str> for AggregationGroupKind {
    fn from(raw: &str) -> Self {
        match raw.trim() {
            "select" => Self::Select,
            "url-test" => Self::UrlTest,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for AggregationGroupKind {
    fn from(raw: String) -> Self {
        Self::from(raw.as_str())
    }
}

impl AsRef<str> for AggregationGroupKind {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for AggregationGroupKind {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl fmt::Display for AggregationGroupKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for AggregationGroupKind {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AggregationGroupKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        if raw.trim().is_empty() {
            return Err(de::Error::custom("proxy-group type cannot be empty"));
        }
        Ok(Self::from(raw))
    }
}

/// DUAL-08-13: a persisted aggregation draft that can be reused later.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationTemplate {
    /// User-chosen template label.
    pub name: String,
    /// The remembered wizard configuration.
    pub draft: AggregationDraft,
    /// RFC3339 instant the template was last saved.
    pub updated_at: String,
}

/// The persisted aggregation selection/options template (DUAL-08-01).
///
/// The draft is the single user-owned input: which source profiles are
/// selected, the target name, and the cleaning/topology switches. Both
/// surfaces edit it and both consume the report derived from it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationDraft {
    /// Selected source profile names, in report order.
    pub source_profiles: Vec<String>,
    /// Name for the profile a merge would produce.
    pub target_name: String,
    /// DUAL-08-02: drop fingerprint-identical nodes (server+port+protocol+
    /// credentials) across the selected sources.
    pub deduplicate: bool,
    /// DUAL-08-02: resolve remaining duplicate *names* by appending an index.
    pub deduplicate_names: bool,
    /// DUAL-08-03: normalise node names to `[ISO] name` so geo clustering
    /// can bucket them.
    pub geo_cluster: bool,
    /// DUAL-08-04/08-05: synthesize the regional `url-test` groups and the
    /// master selector that cascades them.
    pub generate_groups: bool,
    /// Strip emoji characters from node names.
    pub remove_emojis: bool,
    /// DUAL-08-08: regex rename rules applied before cleaning/grouping.
    pub rename_rules: Vec<AggregationRenameRule>,
    /// DUAL-08-10: user-authored groups appended to the synthesized cascade.
    pub custom_groups: Vec<AggregationCustomGroup>,
    /// DUAL-08-09: drop nodes failing the required-field precheck.
    pub availability_precheck: bool,
    /// DUAL-08-12: make the generated profile the active profile (and hot
    /// reload the kernel when the host exposes a Core-owner profile port).
    pub activate_after_create: bool,
}

impl AggregationDraft {
    /// Whether the draft can produce a preview: at least one source profile
    /// selected. Every cleaning/topology switch is additive.
    pub fn is_previewable(&self) -> bool {
        !self.source_profiles.is_empty()
    }
}

/// One ISO region cluster in the report (DUAL-08-03).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegionalClusterSnapshot {
    /// ISO-3166 alpha-2 code, e.g. `HK`.
    pub iso: String,
    /// Native region label, e.g. `香港`.
    pub label: String,
    /// Generated `url-test` group name, e.g. `香港自动测速`.
    pub group_name: String,
    /// Node names in this cluster.
    pub node_names: Vec<String>,
}

/// One synthesized proxy group in the cascade topology (DUAL-08-04/08-05).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneratedGroupSnapshot {
    pub name: String,
    pub group_type: AggregationGroupKind,
    /// DUAL-08-05: whether this is the master selector cascading the regions.
    pub is_master: bool,
    /// DUAL-08-10: whether this group came from the user-authored topology.
    pub is_custom: bool,
    pub members: Vec<String>,
}

/// The format of the rendered aggregation document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AggregationDocumentFormat {
    /// A standalone Mihomo/Clash YAML document.
    #[default]
    MihomoYaml,
}

/// A rendered aggregation document paired with its typed format.
///
/// The bytes are produced by an adapter-owned renderer after the domain has
/// published its structured plan. The wrapper keeps the format explicit and
/// prevents a bare `String` from masquerading as a render contract.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationDocument {
    pub format: AggregationDocumentFormat,
    pub content: String,
}

impl AggregationDocument {
    pub fn mihomo_yaml(content: impl Into<String>) -> Self {
        Self {
            format: AggregationDocumentFormat::MihomoYaml,
            content: content.into(),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.content
    }

    pub fn lines(&self) -> Lines<'_> {
        self.content.lines()
    }

    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    pub fn len(&self) -> usize {
        self.content.len()
    }
}

impl AsRef<str> for AggregationDocument {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Deref for AggregationDocument {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl fmt::Display for AggregationDocument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<String> for AggregationDocument {
    fn from(content: String) -> Self {
        Self::mihomo_yaml(content)
    }
}

impl From<&str> for AggregationDocument {
    fn from(content: &str) -> Self {
        Self::mihomo_yaml(content)
    }
}

impl FromIterator<String> for AggregationDocument {
    fn from_iter<I: IntoIterator<Item = String>>(iter: I) -> Self {
        Self::mihomo_yaml(iter.into_iter().collect::<String>())
    }
}

/// The shared aggregation preview report.
///
/// Produced from a real [`AggregationDraft`] over real profile contents; the
/// counters are the pipeline's own counters, never estimates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregationReport {
    /// The draft this report was produced from.
    pub draft: AggregationDraft,
    /// Sources whose content contributed at least one node.
    pub source_count: usize,
    /// Selected sources that could not be read or parsed.
    pub missing_sources: Vec<String>,
    /// Node count before cleaning.
    pub input_nodes: usize,
    /// Node count after cleaning.
    pub total_nodes: usize,
    /// Nodes removed by fingerprint/name deduplication.
    pub duplicates_removed: usize,
    /// Nodes renamed by country-code normalisation.
    pub renamed_nodes: usize,
    /// DUAL-08-08: nodes renamed by the user's regex rules.
    pub rule_renamed_nodes: usize,
    /// DUAL-08-09: nodes dropped by the required-field precheck.
    pub invalid_nodes_removed: usize,
    /// DUAL-08-09: bounded sample of the precheck findings, one per dropped
    /// node (name plus the first reported problem).
    pub invalid_node_samples: Vec<String>,
    /// Region clusters derived from the surviving nodes.
    pub regions: Vec<RegionalClusterSnapshot>,
    /// Synthesized cascade groups (empty when topology generation is off).
    pub groups: Vec<GeneratedGroupSnapshot>,
    /// Adapter-rendered document with its typed format.
    pub yaml: AggregationDocument,
    /// RFC3339 instant the report was produced.
    pub generated_at: String,
}

impl AggregationReport {
    /// The adapter-authored document format reported with the preview.
    pub fn document_format(&self) -> AggregationDocumentFormat {
        self.yaml.format
    }

    /// The adapter-authored rendered document.
    pub fn document(&self) -> &AggregationDocument {
        &self.yaml
    }

    /// A bounded YAML viewport for the surface preview (DUAL-08-11).
    pub fn yaml_preview(&self, max_lines: usize) -> String {
        let mut lines = self.yaml.content.lines();
        let mut preview: Vec<&str> = lines.by_ref().take(max_lines).collect();
        let truncated = lines.next().is_some();
        if truncated {
            preview.push("...");
        }
        preview.join("\n")
    }

    /// The master selector group when topology generation ran.
    pub fn master_group(&self) -> Option<&GeneratedGroupSnapshot> {
        self.groups.iter().find(|group| group.is_master)
    }
}

/// The activation transition performed while materialising an aggregate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AggregationActivationOutcome {
    #[default]
    NotRequested,
    AlreadySelectedWithoutRuntime,
    AlreadySelectedWithRuntime,
    AlreadySelectedWhileInactive(CoreInactiveLifecycle),
    SelectedWithoutRuntime,
    SelectedWhileInactive(CoreInactiveLifecycle),
    SelectedAndApplied,
    CurrentProfileUpdatedAndApplied,
    CurrentProfileUpdatedWhileInactive(CoreInactiveLifecycle),
}

/// DUAL-08-12: outcome of materialising a draft into a profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AggregatedProfileOutcome {
    /// Sanitized name the profile was saved under.
    pub profile_name: String,
    /// The report the profile was rendered from.
    pub report: AggregationReport,
    /// Exact activation/lifecycle effect; stopped and failed Core states stay
    /// distinct across the application, transport and surfaces.
    pub activation: AggregationActivationOutcome,
    /// DUAL-08-13: the template the draft was remembered under, `None` when
    /// the host store keeps no template sidecar (typed unsupported).
    #[serde(default)]
    pub template_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_kind_serializes_as_the_mihomo_wire_token() {
        assert_eq!(
            serde_json::to_string(&AggregationGroupKind::Select).expect("serialize select"),
            "\"select\""
        );
        assert_eq!(
            serde_json::to_string(&AggregationGroupKind::UrlTest).expect("serialize url-test"),
            "\"url-test\""
        );
        assert_eq!(
            serde_json::from_str::<AggregationGroupKind>("\"future-strategy\"")
                .expect("unknown wire token"),
            AggregationGroupKind::Other("future-strategy".into())
        );
    }

    #[test]
    fn report_carries_the_typed_document_format() {
        let report = AggregationReport {
            yaml: AggregationDocument::mihomo_yaml("mode: rule\n"),
            ..AggregationReport::default()
        };
        assert_eq!(report.yaml.format, AggregationDocumentFormat::MihomoYaml);
        assert_eq!(report.yaml_preview(1), "mode: rule");
    }
}
