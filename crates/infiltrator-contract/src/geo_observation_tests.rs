//! test-intent: behavior
//!
//! Behavior tests for the typed geo observation contract: coordinate
//! validation, the plottable gate, snapshot revision/scope shape, and the
//! typed readback states. No coordinate is ever derived from a node name.

use super::{
    GeoObservationLink, GeoObservationLocation, GeoObservationNode, GeoObservationNodeKind,
    GeoObservationPoint, GeoObservationPrecision, GeoObservationReadback, GeoObservationSnapshot,
    GeoObservationSource, GeoObservationUnknown,
};
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, CoreVersion, EngineId,
};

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

fn city(lat: f64, lon: f64) -> GeoObservationPoint {
    GeoObservationPoint::new(
        lat,
        lon,
        GeoObservationSource::GeoIpDatabase,
        GeoObservationPrecision::City,
    )
    .expect("valid city point")
}

#[test]
fn point_constructor_rejects_fabricated_and_out_of_range_coordinates() {
    assert!(
        GeoObservationPoint::new(
            120.0,
            0.0,
            GeoObservationSource::Configured,
            GeoObservationPrecision::City
        )
        .is_none()
    );
    assert!(
        GeoObservationPoint::new(
            0.0,
            200.0,
            GeoObservationSource::Configured,
            GeoObservationPrecision::City
        )
        .is_none()
    );
    assert!(
        GeoObservationPoint::new(
            f64::NAN,
            0.0,
            GeoObservationSource::Configured,
            GeoObservationPrecision::City
        )
        .is_none()
    );
    let valid = city(51.5, -0.1);
    assert!(valid.is_plottable());
}

#[test]
fn country_precision_is_not_plottable() {
    let country = GeoObservationPoint::new(
        35.0,
        105.0,
        GeoObservationSource::GeoIpDatabase,
        GeoObservationPrecision::Country,
    )
    .expect("valid country point");
    assert!(!country.is_plottable());
    let exact = GeoObservationPoint::new(
        31.23,
        121.47,
        GeoObservationSource::EndpointReported,
        GeoObservationPrecision::Exact,
    )
    .expect("valid exact point");
    assert!(exact.is_plottable());
}

#[test]
fn location_plottable_gate_rejects_unknown_and_country_only() {
    let known = GeoObservationLocation::Known {
        point: city(51.5, -0.1),
    };
    assert!(known.plottable().is_some());

    let country = GeoObservationLocation::Known {
        point: GeoObservationPoint::new(
            35.0,
            105.0,
            GeoObservationSource::GeoIpDatabase,
            GeoObservationPrecision::Country,
        )
        .expect("country point"),
    };
    assert!(country.plottable().is_none());

    let unknown = GeoObservationLocation::Unknown {
        reason: GeoObservationUnknown::NotObserved,
    };
    assert!(unknown.plottable().is_none());
}

fn snapshot() -> GeoObservationSnapshot {
    GeoObservationSnapshot {
        scope: scope(),
        revision: 7,
        nodes: vec![
            GeoObservationNode {
                id: "london".to_owned(),
                label: "London".to_owned(),
                kind: GeoObservationNodeKind::Home,
                location: GeoObservationLocation::Known {
                    point: city(51.5, -0.1),
                },
            },
            GeoObservationNode {
                id: "country".to_owned(),
                label: "Country".to_owned(),
                kind: GeoObservationNodeKind::Exit,
                location: GeoObservationLocation::Known {
                    point: GeoObservationPoint::new(
                        35.0,
                        105.0,
                        GeoObservationSource::GeoIpDatabase,
                        GeoObservationPrecision::Country,
                    )
                    .expect("country point"),
                },
            },
            GeoObservationNode {
                id: "unknown".to_owned(),
                label: "Unknown".to_owned(),
                kind: GeoObservationNodeKind::Relay,
                location: GeoObservationLocation::Unknown {
                    reason: GeoObservationUnknown::SourceEmpty,
                },
            },
        ],
        links: vec![GeoObservationLink {
            from: "london".to_owned(),
            to: "unknown".to_owned(),
            latency_ms: 1_000_000.0,
        }],
    }
}

#[test]
fn snapshot_counts_only_plottable_nodes() {
    let snapshot = snapshot();
    assert_eq!(snapshot.plottable_count(), 1);
    assert!(snapshot.has_plottable());
}

#[test]
fn readback_observed_carries_scope_and_revision() {
    let snapshot = snapshot();
    let readback = GeoObservationReadback::Observed {
        snapshot: snapshot.clone(),
    };
    assert!(readback.is_plottable());
    let GeoObservationReadback::Observed { snapshot: inner } = readback else {
        unreachable!()
    };
    assert_eq!(inner.scope, snapshot.scope);
    assert_eq!(inner.revision, 7);
}

#[test]
fn readback_unobserved_and_unsupported_are_not_plottable() {
    let unobserved = GeoObservationReadback::Unobserved {
        reason: GeoObservationUnknown::NotObserved,
    };
    assert!(!unobserved.is_plottable());
    let unsupported = GeoObservationReadback::Unsupported {
        reason: "no geo observation source".to_owned(),
    };
    assert!(!unsupported.is_plottable());
}

#[test]
fn readback_round_trips_through_serde() {
    let readback = GeoObservationReadback::Observed {
        snapshot: snapshot(),
    };
    let encoded = serde_json::to_string(&readback).expect("serialize readback");
    let decoded: GeoObservationReadback =
        serde_json::from_str(&encoded).expect("deserialize readback");
    assert_eq!(decoded, readback);

    let unsupported = GeoObservationReadback::Unsupported {
        reason: "no source".to_owned(),
    };
    let encoded = serde_json::to_string(&unsupported).expect("serialize unsupported");
    let decoded: GeoObservationReadback =
        serde_json::from_str(&encoded).expect("deserialize unsupported");
    assert_eq!(decoded, unsupported);
}
