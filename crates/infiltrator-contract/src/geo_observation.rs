//! Typed geographic observation for the globe page.
//!
//! This module is the single authoritative source for "which coordinates have
//! been observed for the network nodes of one core scope". It deliberately
//! carries no coordinate derived from a node name, an emoji flag, a latency
//! sample or any other proxy: every [`GeoObservationPoint`] is a real
//! observation tagged with its source and precision, and a country-level or
//! unknown observation never becomes a plottable point.
//!
//! The readback is typed: an [`GeoObservationReadback::Observed`] snapshot is
//! revision- and scope-bound; [`GeoObservationReadback::Unobserved`] states
//! that the owner is live but no plottable observation has arrived;
//! [`GeoObservationReadback::Unsupported`] states that the host cannot observe
//! geo at all. UI surfaces render from this readback and never invent a
//! coordinate.

use lurker_core_contract::identity::CoreScope;
use serde::{Deserialize, Serialize};

/// Where a real coordinate observation came from. Each variant denotes an
/// actual observation source; there is deliberately no variant for a value
/// derived from a node name, emoji, latency or any other proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoObservationSource {
    /// A GeoIP database (for example MaxMind) lookup for an observed address.
    GeoIpDatabase,
    /// A coordinate configured by the operator or the user.
    Configured,
    /// The endpoint itself reported its coordinate.
    EndpointReported,
}

/// How precise an observed coordinate is. `Country` carries no point:
/// plotting a country centroid would fabricate a location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoObservationPrecision {
    /// Country-level only — deliberately not plottable.
    Country,
    /// City-level.
    City,
    /// Exact coordinates.
    Exact,
}

impl GeoObservationPrecision {
    /// Only city- or exact-precision observations may be plotted.
    pub const fn is_plottable(self) -> bool {
        matches!(self, Self::City | Self::Exact)
    }
}

/// Why a node has no plottable location. This is explicit data, never a
/// fallback coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoObservationUnknown {
    /// No observation has arrived yet.
    NotObserved,
    /// The source returned no geographic data.
    SourceEmpty,
    /// The source is disabled or unavailable.
    SourceUnavailable,
    /// Only country-level data is known; no point may be invented.
    CountryOnly,
}

/// A validated geographic coordinate in decimal degrees.
///
/// The only constructor validates finite range, so a fabricated or
/// out-of-range value can never become a [`GeoObservationPoint`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoObservationPoint {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub source: GeoObservationSource,
    pub precision: GeoObservationPrecision,
}

impl GeoObservationPoint {
    /// The only constructor. Returns `None` for non-finite or out-of-range
    /// input so no fabricated coordinate survives.
    pub fn new(
        lat_deg: f64,
        lon_deg: f64,
        source: GeoObservationSource,
        precision: GeoObservationPrecision,
    ) -> Option<Self> {
        if !lat_deg.is_finite() || !lon_deg.is_finite() {
            return None;
        }
        if !(-90.0..=90.0).contains(&lat_deg) || !(-180.0..=180.0).contains(&lon_deg) {
            return None;
        }
        Some(Self {
            lat_deg,
            lon_deg,
            source,
            precision,
        })
    }

    /// Whether this observation may become a plotted point.
    pub const fn is_plottable(self) -> bool {
        self.precision.is_plottable()
    }
}

/// A node's location: a real source-tagged observation, or an explicit
/// unknown. There is no third state and no default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeoObservationLocation {
    Known { point: GeoObservationPoint },
    Unknown { reason: GeoObservationUnknown },
}

impl GeoObservationLocation {
    /// The plottable coordinate, or `None` for an unknown or country-only
    /// observation. This is the one gate every marker and arc must pass.
    pub fn plottable(self) -> Option<GeoObservationPoint> {
        match self {
            GeoObservationLocation::Known { point } if point.is_plottable() => Some(point),
            _ => None,
        }
    }
}

/// The category of an observed network node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeoObservationNodeKind {
    Home,
    Relay,
    Exit,
    Direct,
    Reject,
}

/// One observed node. Its location is required at construction, so a node can
/// never exist without a provenance-bearing [`GeoObservationLocation`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoObservationNode {
    pub id: String,
    pub label: String,
    pub kind: GeoObservationNodeKind,
    pub location: GeoObservationLocation,
}

/// A directed link between two observed nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoObservationLink {
    pub from: String,
    pub to: String,
    pub latency_ms: f64,
}

/// The authoritative geo observation snapshot for one core scope.
///
/// `scope` binds the snapshot to one activation of one core instance;
/// `revision` is a monotonic counter so consumers can tell a fresh observation
/// from a stale one. The snapshot is the single source of every coordinate the
/// globe page renders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeoObservationSnapshot {
    pub scope: CoreScope,
    pub revision: u64,
    pub nodes: Vec<GeoObservationNode>,
    pub links: Vec<GeoObservationLink>,
}

impl GeoObservationSnapshot {
    /// How many nodes carry a plottable (city/exact) coordinate.
    pub fn plottable_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|node| node.location.plottable().is_some())
            .count()
    }

    /// Whether any node can be plotted at all.
    pub fn has_plottable(&self) -> bool {
        self.plottable_count() > 0
    }
}

/// The typed readback of a geo observation read.
///
/// Exactly one state applies: a scope-bound observed snapshot, an
/// unobserved owner, or a host that cannot observe geo at all. There is no
/// implicit "maybe" state and no string status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeoObservationReadback {
    /// A scope-bound, revision-stamped observation.
    Observed { snapshot: GeoObservationSnapshot },
    /// The owner is live but no plottable observation has arrived.
    Unobserved { reason: GeoObservationUnknown },
    /// The host cannot observe geo at all.
    Unsupported { reason: String },
}

impl GeoObservationReadback {
    /// Whether this readback carries a plottable projection.
    pub fn is_plottable(&self) -> bool {
        matches!(
            self,
            GeoObservationReadback::Observed { snapshot } if snapshot.has_plottable()
        )
    }
}

impl Default for GeoObservationReadback {
    fn default() -> Self {
        Self::Unobserved {
            reason: GeoObservationUnknown::NotObserved,
        }
    }
}

#[cfg(test)]
#[path = "geo_observation_tests.rs"]
mod tests;
