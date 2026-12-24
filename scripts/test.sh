#!/usr/bin/env bash
set -euo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != "--no-run" && "$1" != "--guards-only" ) ]]; then
  echo "usage: bash scripts/test.sh [--no-run|--guards-only]" >&2
  exit 2
fi
if [[ "${MUSICFROG_SKIP_GUARDS:-0}" != "1" ]]; then
  bash scripts/quality/check-structure.sh
fi
if [[ "${1:-}" == "--guards-only" ]]; then exit 0; fi
# Compile the Rust authority and resolve all declared anchors against real discovery.
if [[ "${MUSICFROG_SKIP_PARITY:-0}" != "1" ]]; then
  python3 scripts/parity/resolve_surface_evidence.py --report-json target/parity/evidence.json
fi
# Keep local runs conservative; CI sets these to 4 explicitly in its workflow env.
build_jobs="${MUSICFROG_BUILD_JOBS:-2}"
test_threads="${MUSICFROG_TEST_THREADS:-2}"
if [[ "${1:-}" == "--no-run" ]]; then
  exec cargo nextest run --locked --workspace --features infiltrator-slint/capture-tools --build-jobs "$build_jobs" --test-threads "$test_threads" --no-run
fi
exec cargo nextest run --locked --workspace --features infiltrator-slint/capture-tools --no-fail-fast --build-jobs "$build_jobs" --test-threads "$test_threads"
