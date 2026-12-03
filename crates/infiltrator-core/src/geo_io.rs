//! Operator-configured geo observation adapter.
//!
//! The globe page only plots coordinates that a real observation produced.
//! This adapter is the file-backed "operator configured" source: an operator
//! declares node coordinates (for example from a GeoIP lookup they ran) in a
//! JSON file, and the adapter publishes them as a scope-bound
//! [`GeoObservationSnapshot`]. It never derives a coordinate from a node name,
//! flag, latency or any other proxy; a country-only or invalid entry becomes an
//! explicit [`GeoObservationUnknown`] and is never plotted.
//!
//! A host with no configured file returns a typed unsupported rejection, so the
//! application publishes `GeoObservationReadback::Unsupported` instead of an
//! empty or fabricated globe.

use async_trait::async_trait;
use infiltrator_contract::geo_observation::{
    GeoObservationLink, GeoObservationLocation, GeoObservationNode, GeoObservationNodeKind,
    GeoObservationPoint, GeoObservationPrecision, GeoObservationSnapshot, GeoObservationSource,
    GeoObservationUnknown,
};
use infiltrator_ports::geo_observation::GeoObservationPort;
use lurker_core_contract::error::Failure;
use lurker_core_contract::identity::CoreScope;
use lurker_core_ports::error::PortError;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// One operator-declared node in the geo observation file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfiguredNode {
    id: String,
    label: String,
    kind: GeoObservationNodeKind,
    lat: f64,
    lon: f64,
    precision: GeoObservationPrecision,
    #[serde(default)]
    source: Option<GeoObservationSource>,
}

/// One operator-declared link in the geo observation file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfiguredLink {
    from: String,
    to: String,
    latency_ms: f64,
}

/// The JSON document an operator writes.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfiguredObservationFile {
    nodes: Vec<ConfiguredNode>,
    #[serde(default)]
    links: Vec<ConfiguredLink>,
}

/// File-backed `GeoObservationPort` for operator-declared coordinates.
pub struct ConfiguredGeoObservationPort {
    path: PathBuf,
    revision: AtomicU64,
}

impl ConfiguredGeoObservationPort {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            revision: AtomicU64::new(0),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_document(&self) -> Result<ConfiguredObservationFile, PortError> {
        let contents = match fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(PortError::Rejected(Failure::unsupported(format!(
                    "no operator geo observation file configured at {}",
                    self.path.display()
                ))));
            }
            Err(error) => {
                return Err(PortError::Io(format!(
                    "reading {} failed: {error}",
                    self.path.display()
                )));
            }
        };
        serde_json::from_str(&contents).map_err(|error| {
            PortError::Failed(format!(
                "{} is not a valid geo observation file: {error}",
                self.path.display()
            ))
        })
    }
}

fn location_for(node: &ConfiguredNode) -> GeoObservationLocation {
    if node.precision == GeoObservationPrecision::Country {
        return GeoObservationLocation::Unknown {
            reason: GeoObservationUnknown::CountryOnly,
        };
    }
    match GeoObservationPoint::new(
        node.lat,
        node.lon,
        node.source.unwrap_or(GeoObservationSource::Configured),
        node.precision,
    ) {
        Some(point) => GeoObservationLocation::Known { point },
        None => GeoObservationLocation::Unknown {
            reason: GeoObservationUnknown::SourceEmpty,
        },
    }
}

#[async_trait]
impl GeoObservationPort for ConfiguredGeoObservationPort {
    async fn observe(&self, scope: &CoreScope) -> Result<GeoObservationSnapshot, PortError> {
        let document = self.read_document()?;
        let known_ids: BTreeSet<&str> =
            document.nodes.iter().map(|node| node.id.as_str()).collect();
        let mut links = Vec::with_capacity(document.links.len());
        for link in &document.links {
            if !known_ids.contains(link.from.as_str()) || !known_ids.contains(link.to.as_str()) {
                return Err(PortError::Failed(format!(
                    "geo observation link {} -> {} references an unknown node",
                    link.from, link.to
                )));
            }
            links.push(GeoObservationLink {
                from: link.from.clone(),
                to: link.to.clone(),
                latency_ms: link.latency_ms,
            });
        }
        let nodes = document
            .nodes
            .iter()
            .map(|node| GeoObservationNode {
                id: node.id.clone(),
                label: node.label.clone(),
                kind: node.kind,
                location: location_for(node),
            })
            .collect();
        let revision = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(GeoObservationSnapshot {
            scope: scope.clone(),
            revision,
            nodes,
            links,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ConfiguredGeoObservationPort;
    use infiltrator_contract::geo_observation::{
        GeoObservationLocation, GeoObservationPrecision, GeoObservationSource,
        GeoObservationUnknown,
    };
    use infiltrator_ports::geo_observation::GeoObservationPort;
    use lurker_core_contract::error::ErrorCode;
    use lurker_core_contract::identity::{
        CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
    };
    use lurker_core_ports::error::PortError;
    use std::fs;
    use std::path::PathBuf;

    fn scope() -> CoreScope {
        CoreScope {
            identity: CoreIdentity::new(
                EngineId::mihomo(),
                CoreInstanceId::new("desktop-main").expect("instance id"),
                Some(CoreVersion::new("1.19.12").expect("version")),
            ),
            generation: CoreGeneration::new(1),
            session_token: None,
        }
    }

    fn write_fixture(contents: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("geo-observations.json");
        fs::write(&path, contents).expect("write fixture");
        (dir, path)
    }

    #[tokio::test]
    async fn a_missing_file_is_a_typed_unsupported_rejection() {
        let dir = tempfile::tempdir().expect("temp dir");
        let port = ConfiguredGeoObservationPort::new(dir.path().join("absent.json"));
        let error = port.observe(&scope()).await.expect_err("no file");
        assert!(
            matches!(&error, PortError::Rejected(failure) if failure.code == ErrorCode::Unsupported),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn a_city_node_becomes_a_plottable_configured_point() {
        let (_dir, path) = write_fixture(
            r#"{
                "nodes": [{
                    "id": "hk",
                    "label": "Hong Kong",
                    "kind": "exit",
                    "lat": 22.3193,
                    "lon": 114.1694,
                    "precision": "city"
                }]
            }"#,
        );
        let port = ConfiguredGeoObservationPort::new(path);
        let snapshot = port.observe(&scope()).await.expect("observation");

        assert_eq!(snapshot.scope, scope());
        assert_eq!(snapshot.revision, 1);
        assert_eq!(snapshot.plottable_count(), 1);
        let location = snapshot.nodes[0].location;
        match location {
            GeoObservationLocation::Known { point } => {
                assert_eq!(point.source, GeoObservationSource::Configured);
                assert_eq!(point.precision, GeoObservationPrecision::City);
            }
            other => panic!("expected a configured point, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_country_only_entry_is_never_plotted() {
        let (_dir, path) = write_fixture(
            r#"{
                "nodes": [{
                    "id": "sg",
                    "label": "Singapore",
                    "kind": "relay",
                    "lat": 1.3521,
                    "lon": 103.8198,
                    "precision": "country"
                }]
            }"#,
        );
        let port = ConfiguredGeoObservationPort::new(path);
        let snapshot = port.observe(&scope()).await.expect("observation");

        assert_eq!(snapshot.plottable_count(), 0);
        assert_eq!(
            snapshot.nodes[0].location,
            GeoObservationLocation::Unknown {
                reason: GeoObservationUnknown::CountryOnly
            }
        );
    }

    #[tokio::test]
    async fn an_out_of_range_coordinate_is_rejected_not_invented() {
        let (_dir, path) = write_fixture(
            r#"{
                "nodes": [{
                    "id": "bad",
                    "label": "Bad",
                    "kind": "direct",
                    "lat": 120.0,
                    "lon": 200.0,
                    "precision": "exact"
                }]
            }"#,
        );
        let port = ConfiguredGeoObservationPort::new(path);
        let snapshot = port.observe(&scope()).await.expect("observation");

        assert_eq!(snapshot.plottable_count(), 0);
        assert_eq!(
            snapshot.nodes[0].location,
            GeoObservationLocation::Unknown {
                reason: GeoObservationUnknown::SourceEmpty
            }
        );
    }

    #[tokio::test]
    async fn a_dangling_link_fails_closed() {
        let (_dir, path) = write_fixture(
            r#"{
                "nodes": [{
                    "id": "hk",
                    "label": "Hong Kong",
                    "kind": "exit",
                    "lat": 22.3193,
                    "lon": 114.1694,
                    "precision": "city"
                }],
                "links": [{ "from": "hk", "to": "missing", "latency_ms": 12.0 }]
            }"#,
        );
        let port = ConfiguredGeoObservationPort::new(path);
        let error = port.observe(&scope()).await.expect_err("dangling link");
        assert!(matches!(error, PortError::Failed(_)), "{error:?}");
    }

    #[tokio::test]
    async fn revision_advances_on_every_observation() {
        let (_dir, path) = write_fixture(r#"{ "nodes": [] }"#);
        let port = ConfiguredGeoObservationPort::new(path);

        assert_eq!(port.observe(&scope()).await.expect("first").revision, 1);
        assert_eq!(port.observe(&scope()).await.expect("second").revision, 2);
    }
}
