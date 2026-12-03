//! The one cross-surface catalogue of external resources.
//!
//! Upstream FlClash has a standalone Resources destination that lists Geo
//! databases, remote icon sets, rule providers, scripts and MITM modules, and
//! offers one "update all" action. This product has a narrower, typed external
//! resource boundary: the rule-provider rows already published in
//! `infiltrator_contract::surface_snapshot::RulesPageSnapshot` are the
//! resources a surface may list, and the existing
//! `RefreshRuleProviders` command is the only bulk refresh scope.
//!
//! The projection keeps that boundary in one place. It never invents rows for
//! resource families the owner does not publish, and it names every family the
//! product deliberately does not expose instead of silently omitting it.

use infiltrator_contract::rule_provider_snapshot::RuleProviderSnapshot;

/// The exact scope a surface's "update all" control covers.
///
/// A single variant is intentional: it documents the present owner boundary.
/// Adding a resource family to bulk refresh requires a typed variant and a
/// matching command, not a second boolean beside this value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResourceBulkRefreshScope {
    /// Refresh every rule provider the active profile declares.
    #[default]
    RuleProviders,
}

/// An upstream resource family this product does not expose as a catalogue.
///
/// The variant carries the reason, so a surface never renders a missing
/// family as an empty list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceFamilyUnavailable {
    /// Geo databases have an asynchronous refresh trigger but no per-asset
    /// inventory readback (MMDB/ASN/GeoIP/GeoSite rows and file facts).
    GeoDatabaseInventory,
    /// Icon sets are bundled design resources, not user-managed remote files.
    RemoteIconSets,
    /// Scripts are a local editor/export facility, not a remote resource list.
    RemoteScripts,
    /// This product does not implement MITM modules.
    MitmModules,
}

impl ResourceFamilyUnavailable {
    /// Every unavailable family, in the order the manifest publishes them.
    pub const ALL: [Self; 4] = [
        Self::GeoDatabaseInventory,
        Self::RemoteIconSets,
        Self::RemoteScripts,
        Self::MitmModules,
    ];

    /// A stable surface/debug identity for the family.
    pub const fn id(self) -> &'static str {
        match self {
            Self::GeoDatabaseInventory => "geo_database_inventory",
            Self::RemoteIconSets => "remote_icon_sets",
            Self::RemoteScripts => "remote_scripts",
            Self::MitmModules => "mitm_modules",
        }
    }
}

/// The shared external-resource catalogue.
///
/// `rule_providers` is the owner-published row set; the surface renders those
/// rows and does not keep a second provider list. `bulk_refresh` names the one
/// command scope the surface may submit. `unavailable_families` records the
/// upstream families this product does not expose, so the manifest is complete
/// about its own boundary without fabricating entries.
#[derive(Clone, Debug, PartialEq)]
pub struct ResourceManifestProjection {
    pub rule_providers: Vec<RuleProviderSnapshot>,
    pub bulk_refresh: ResourceBulkRefreshScope,
    pub unavailable_families: Vec<ResourceFamilyUnavailable>,
}

impl Default for ResourceManifestProjection {
    fn default() -> Self {
        Self {
            rule_providers: Vec::new(),
            bulk_refresh: ResourceBulkRefreshScope::RuleProviders,
            unavailable_families: ResourceFamilyUnavailable::ALL.to_vec(),
        }
    }
}

impl ResourceManifestProjection {
    /// Number of provider rows the owner published.
    pub fn rule_provider_count(&self) -> usize {
        self.rule_providers.len()
    }

    /// Number of provider rows that carry the owner-fenced controller identity
    /// needed for a per-row refresh.
    pub fn refreshable_rule_provider_count(&self) -> usize {
        self.rule_providers
            .iter()
            .filter(|provider| provider.controller.is_some())
            .count()
    }
}

/// Project the owner-published provider rows into the shared manifest.
///
/// The rows are the contract owner's exact values; this function adds only the
/// product's bulk-refresh scope and its explicit unavailable-family boundary.
pub fn project_resource_manifest(
    rule_providers: &[RuleProviderSnapshot],
) -> ResourceManifestProjection {
    ResourceManifestProjection {
        rule_providers: rule_providers.to_vec(),
        bulk_refresh: ResourceBulkRefreshScope::RuleProviders,
        unavailable_families: ResourceFamilyUnavailable::ALL.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use infiltrator_contract::rule_provider_runtime::{RuleProviderId, RuleProviderRevision};
    use infiltrator_contract::rule_provider_snapshot::RuleProviderControllerReference;
    use lurker_core_contract::identity::EngineId;

    fn provider(name: &str, has_controller: bool) -> RuleProviderSnapshot {
        RuleProviderSnapshot {
            name: name.to_owned(),
            provider_type: "mrs".to_owned(),
            rule_count: 42,
            behavior: "domain".to_owned(),
            vehicle_type: "File".to_owned(),
            updated_at: "2026-12-02 10:00:00".to_owned(),
            controller: has_controller.then(|| RuleProviderControllerReference {
                id: RuleProviderId::new(EngineId::new("mihomo").expect("fixture engine id"), name)
                    .expect("fixture provider id"),
                inventory_revision: RuleProviderRevision::new(1)
                    .expect("fixture provider revision"),
            }),
            source_url: Some("https://example.invalid/provider.mrs".to_owned()),
            refresh_interval_secs: Some(86_400),
            cache_fingerprint: None,
        }
    }

    #[test]
    fn manifest_keeps_the_owner_published_rows_verbatim() {
        let rows = vec![provider("remote-a", true), provider("local-b", false)];
        let manifest = project_resource_manifest(&rows);

        assert_eq!(manifest.rule_providers, rows);
        assert_eq!(manifest.rule_provider_count(), 2);
        assert_eq!(manifest.refreshable_rule_provider_count(), 1);
        assert_eq!(
            manifest.bulk_refresh,
            ResourceBulkRefreshScope::RuleProviders
        );
    }

    #[test]
    fn manifest_names_every_unavailable_family_without_fabricating_rows() {
        let manifest = project_resource_manifest(&[]);

        assert!(manifest.rule_providers.is_empty());
        assert_eq!(
            manifest.unavailable_families,
            ResourceFamilyUnavailable::ALL.to_vec()
        );
        assert_eq!(
            manifest
                .unavailable_families
                .iter()
                .map(|family| family.id())
                .collect::<Vec<_>>(),
            vec![
                "geo_database_inventory",
                "remote_icon_sets",
                "remote_scripts",
                "mitm_modules"
            ]
        );
    }

    #[test]
    fn default_manifest_is_bounded_but_not_an_observed_empty_catalogue() {
        let manifest = ResourceManifestProjection::default();

        assert_eq!(manifest.rule_provider_count(), 0);
        assert_eq!(
            manifest.bulk_refresh,
            ResourceBulkRefreshScope::RuleProviders
        );
        assert_eq!(manifest.unavailable_families.len(), 4);
    }
}
