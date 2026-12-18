"""Current products. A capture target is not an attestation of its pixels."""

PRODUCT_LINE = "0.81"
SURFACE_PACKAGES = {"nsh": "infiltrator-nsh", "slint": "infiltrator-slint"}
SURFACES = tuple(SURFACE_PACKAGES)
CANONICAL_MATRIX = {
    "nsh": "scripts/parity/capture_nsh_scenarios.tsv",
    "slint": "scripts/capture_slint_scenarios.tsv",
}
