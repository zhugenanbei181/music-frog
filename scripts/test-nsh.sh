#!/usr/bin/env bash
set -euo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != "--guards-only" ) ]]; then
  echo "usage: bash scripts/test-nsh.sh [--guards-only]" >&2
  exit 2
fi
bash scripts/quality/check-structure.sh
if [[ "${1:-}" == "--guards-only" ]]; then exit 0; fi
# Keep local runs conservative; CI sets these to 4 explicitly in its workflow env.
build_jobs="${MUSICFROG_BUILD_JOBS:-2}"
test_threads="${MUSICFROG_TEST_THREADS:-2}"
# Peer evidence remains a two-surface check even when only NSH tests are run.
python3 scripts/parity/resolve_surface_evidence.py --report-json target/parity/evidence.json
for crate_name in infiltrator-nsh infiltrator-slint; do
  feature_args=()
  if [[ "$crate_name" == "infiltrator-slint" ]]; then
    feature_args=(--features capture-tools)
  fi
  cargo nextest run --locked -p "$crate_name" "${feature_args[@]}" --build-jobs "$build_jobs" --test-threads "$test_threads"
  cargo clippy --locked -p "$crate_name" "${feature_args[@]}" --all-targets -- -D warnings
  cargo fmt -p "$crate_name" --check
done
