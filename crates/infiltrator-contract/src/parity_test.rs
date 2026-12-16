use super::FeatureId;
use std::collections::BTreeSet;

#[test]
fn declarations_cover_the_typed_registry_without_duplicate_or_missing_cells() {
    let ids: BTreeSet<_> = FeatureId::ALL
        .iter()
        .map(|feature| feature.spec().id)
        .collect();
    assert_eq!(
        ids.len(),
        FeatureId::ALL.len(),
        "duplicate feature identity"
    );
    let manifest = include_str!("../../../scripts/parity/cross_surface_manifest.tsv");
    let evidence = include_str!("../../../scripts/parity/feature_evidence.tsv");
    let mut surfaces = BTreeSet::new();
    for line in manifest.lines().skip(1) {
        let cells: Vec<_> = line.split('\t').collect();
        assert_eq!(cells.len(), 6, "malformed manifest row: {line}");
        assert!(ids.contains(cells[0]), "unknown feature: {}", cells[0]);
        assert!(["nsh", "slint"].contains(&cells[1]));
        assert!(
            surfaces.insert((cells[0], cells[1])),
            "duplicate surface cell"
        );
    }
    let expected_surfaces: BTreeSet<_> = ids
        .iter()
        .flat_map(|id| [(*id, "nsh"), (*id, "slint")])
        .collect();
    assert_eq!(surfaces, expected_surfaces);
    // A route is not proof. With no route, even a capture plan is invalid.
    let page = |id: &str, surface: &str| {
        let spec = FeatureId::ALL
            .iter()
            .find(|feature| feature.spec().id == id)
            .expect("registered feature")
            .spec();
        match surface {
            "nsh" => spec.nsh_page,
            "slint" => spec.slint_page,
            _ => panic!("unregistered surface: {surface}"),
        }
    };
    for line in manifest.lines().skip(1) {
        let cells: Vec<_> = line.split('\t').collect();
        if page(cells[0], cells[1]).is_empty() {
            assert_eq!(cells[2], "pending", "no carrier: {line}");
        }
    }
    let mut levels = BTreeSet::new();
    for line in evidence.lines().skip(1) {
        let cells: Vec<_> = line.split('\t').collect();
        assert_eq!(cells.len(), 7, "malformed evidence row: {line}");
        if cells[2] == "scenario" && cells[3] == "anchored" {
            assert!(!page(cells[0], cells[1]).is_empty(), "no carrier: {line}");
            let prefix = format!("infiltrator-{}::", cells[1]);
            assert!(
                cells[4].split(';').all(|test| test.starts_with(&prefix)),
                "cross-surface anchor: {line}"
            );
        }
        assert!(
            levels.insert((cells[0], cells[1], cells[2])),
            "duplicate evidence cell"
        );
    }
    let expected_levels: BTreeSet<_> = surfaces
        .iter()
        .flat_map(|(id, surface)| [(*id, *surface, "contract"), (*id, *surface, "scenario")])
        .collect();
    assert_eq!(levels, expected_levels);
}
